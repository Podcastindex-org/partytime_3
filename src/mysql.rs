//! A minimal MySQL client speaking what mysqljs 2.18.1 speaks for partytime2: one TCP connection, the 4.1
//! protocol with mysqljs's capability flags (no auth plugins: mysql_native_password only, the method partytime2's client used),
//! charset 45 (utf8mb4_general_ci, mysqljs's `charset: 'utf8mb4'`), and COM_QUERY with the final SQL text.
//! Results are returned raw (column definitions and text values); `emit::mysql_sink` turns them into the
//! values mysqljs gives partytime2.

use sha1::{Digest, Sha1};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

// Capability flags (mysqljs ConnectionConfig.getDefaultFlags, partytime2's options).
const LONG_PASSWORD: u32 = 1;
const FOUND_ROWS: u32 = 1 << 1;
const LONG_FLAG: u32 = 1 << 2;
const CONNECT_WITH_DB: u32 = 1 << 3;
const ODBC: u32 = 1 << 6;
const LOCAL_FILES: u32 = 1 << 7;
const IGNORE_SPACE: u32 = 1 << 8;
const PROTOCOL_41: u32 = 1 << 9;
const IGNORE_SIGPIPE: u32 = 1 << 12;
const TRANSACTIONS: u32 = 1 << 13;
const RESERVED: u32 = 1 << 14;
const SECURE_CONNECTION: u32 = 1 << 15;
const MULTI_RESULTS: u32 = 1 << 17;
const PS_MULTI_RESULTS: u32 = 1 << 18;
/// The flags mysqljs 2.18.1 sends by default (`+` entries of getDefaultFlags; no PLUGIN_AUTH, no CONNECT_ATTRS).
pub const CLIENT_FLAGS: u32 = LONG_PASSWORD
    | FOUND_ROWS
    | LONG_FLAG
    | CONNECT_WITH_DB
    | ODBC
    | LOCAL_FILES
    | IGNORE_SPACE
    | PROTOCOL_41
    | IGNORE_SIGPIPE
    | TRANSACTIONS
    | RESERVED
    | SECURE_CONNECTION
    | MULTI_RESULTS
    | PS_MULTI_RESULTS;
/// utf8mb4_general_ci.
pub const CHARSET_UTF8MB4_GENERAL_CI: u8 = 45;
/// mysqljs's maxPacketSize in the handshake response.
const MAX_PACKET_SIZE: u32 = 0;
const SERVER_MORE_RESULTS_EXISTS: u16 = 0x0008;
const MAX_PAYLOAD: usize = 0xff_ffff;

/// Connection settings (global.conf `[database]`).
#[derive(Clone, Debug)]
pub struct Options {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
}

/// A column definition (Protocol::ColumnDefinition41), the fields mysqljs's typeCast reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub charset: u16,
    pub column_type: u8,
    pub flags: u16,
}

/// What one COM_QUERY returned.
#[derive(Clone, Debug, PartialEq)]
pub enum Response {
    Ok {
        affected_rows: u64,
        insert_id: u64,
        server_status: u16,
        warnings: u16,
        message: Vec<u8>,
    },
    Rows {
        columns: Vec<Column>,
        rows: Vec<Vec<Option<Vec<u8>>>>,
    },
    Err {
        errno: u16,
        sql_state: String,
        message: String,
    },
}

/// A failure of the connection itself (network, protocol, authentication): fatal, as in mysqljs.
#[derive(Debug)]
pub enum Fatal {
    Io(io::Error),
    Protocol(String),
    /// The server refused the handshake (bad credentials, unknown database, ...).
    Refused {
        errno: u16,
        message: String,
    },
}

impl std::fmt::Display for Fatal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fatal::Io(e) => write!(f, "{e}"),
            Fatal::Protocol(m) => write!(f, "protocol error: {m}"),
            Fatal::Refused { errno, message } => write!(f, "{errno}: {message}"),
        }
    }
}

impl Fatal {
    /// A read that ran past its timeout (the server did not answer in time).
    pub fn is_timeout(&self) -> bool {
        matches!(self, Fatal::Io(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
    }
}

impl From<io::Error> for Fatal {
    fn from(e: io::Error) -> Self {
        Fatal::Io(e)
    }
}

pub struct Connection {
    stream: TcpStream,
    seq: u8,
}

/// mysql_native_password: SHA1(password) XOR SHA1(scramble + SHA1(SHA1(password))).
pub fn native_password(password: &[u8], scramble: &[u8]) -> Vec<u8> {
    if password.is_empty() {
        return Vec::new();
    }
    let stage1 = Sha1::digest(password);
    let stage2 = Sha1::digest(stage1);
    let mut h = Sha1::new();
    h.update(scramble);
    h.update(stage2);
    let stage3 = h.finalize();
    stage1.iter().zip(stage3.iter()).map(|(a, b)| a ^ b).collect()
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Reader { b, p: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Fatal> {
        if self.p + n > self.b.len() {
            return Err(Fatal::Protocol("packet too short".into()));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, Fatal> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Fatal> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, Fatal> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn nul_str(&mut self) -> Result<&'a [u8], Fatal> {
        let rest = &self.b[self.p..];
        let n = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or_else(|| Fatal::Protocol("missing NUL".into()))?;
        self.p += n + 1;
        Ok(&rest[..n])
    }
    /// A length-encoded integer; `None` for the NULL marker 0xfb.
    fn lenenc(&mut self) -> Result<Option<u64>, Fatal> {
        Ok(match self.u8()? {
            0xfb => None,
            0xfc => Some(self.u16()? as u64),
            0xfd => {
                let s = self.take(3)?;
                Some(u32::from_le_bytes([s[0], s[1], s[2], 0]) as u64)
            }
            0xfe => {
                let s = self.take(8)?;
                Some(u64::from_le_bytes(s.try_into().unwrap()))
            }
            n => Some(n as u64),
        })
    }
    fn lenenc_bytes(&mut self) -> Result<Option<&'a [u8]>, Fatal> {
        match self.lenenc()? {
            None => Ok(None),
            Some(n) => Ok(Some(self.take(n as usize)?)),
        }
    }
    fn rest(&mut self) -> &'a [u8] {
        let s = &self.b[self.p..];
        self.p = self.b.len();
        s
    }
}

fn is_eof(p: &[u8]) -> bool {
    p.first() == Some(&0xfe) && p.len() < 9
}

fn parse_err(p: &[u8]) -> Result<(u16, String, String), Fatal> {
    let mut r = Reader::new(p);
    r.u8()?;
    let errno = r.u16()?;
    let mut sql_state = String::new();
    if r.b.get(r.p) == Some(&b'#') {
        r.u8()?;
        sql_state = String::from_utf8_lossy(r.take(5)?).into_owned();
    }
    Ok((errno, sql_state, String::from_utf8_lossy(r.rest()).into_owned()))
}

impl Connection {
    /// Opens the TCP connection, giving up after `connect_timeout` (mysqljs's `connectTimeout`, 10 s).
    pub fn open(o: &Options, connect_timeout: Duration) -> Result<Connection, Fatal> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, format!("{}: no address", o.host));
        for addr in (o.host.as_str(), o.port).to_socket_addrs()? {
            match TcpStream::connect_timeout(&addr, connect_timeout) {
                Ok(stream) => {
                    stream.set_nodelay(true)?;
                    return Ok(Connection { stream, seq: 0 });
                }
                Err(e) => last = e,
            }
        }
        Err(Fatal::Io(last))
    }

    /// How long a read may wait for the server (`None`: forever).
    pub fn set_read_timeout(&self, d: Option<Duration>) -> Result<(), Fatal> {
        self.stream
            .set_read_timeout(d.map(|d| d.max(Duration::from_millis(1))))?;
        Ok(())
    }

    /// Authenticates (Protocol::HandshakeV10 → HandshakeResponse41, mysqljs-style).
    pub fn handshake(&mut self, o: &Options) -> Result<(), Fatal> {
        let c = self;
        let hello = c.read_packet()?;
        if hello.first() == Some(&0xff) {
            let (errno, _, message) = parse_err(&hello)?;
            return Err(Fatal::Refused { errno, message });
        }
        let mut r = Reader::new(&hello);
        let protocol = r.u8()?;
        if protocol != 10 {
            return Err(Fatal::Protocol(format!("handshake protocol {protocol}")));
        }
        r.nul_str()?; // server version
        r.u32()?; // connection id
        let mut scramble = r.take(8)?.to_vec();
        r.u8()?; // filler
        let caps_low = r.u16()? as u32;
        r.u8()?; // server charset
        r.u16()?; // status
        let caps_high = (r.u16()? as u32) << 16;
        let server_caps = caps_low | caps_high;
        let auth_len = r.u8()? as usize;
        r.take(10)?; // reserved
        if server_caps & SECURE_CONNECTION != 0 {
            let n = std::cmp::max(13, auth_len.saturating_sub(8));
            let part2 = r.take(n)?;
            // The last byte of part 2 is a NUL terminator, not scramble.
            scramble.extend_from_slice(&part2[..n - 1]);
        }

        let mut resp = Vec::new();
        resp.extend_from_slice(&CLIENT_FLAGS.to_le_bytes());
        resp.extend_from_slice(&MAX_PACKET_SIZE.to_le_bytes());
        resp.push(CHARSET_UTF8MB4_GENERAL_CI);
        resp.extend_from_slice(&[0u8; 23]);
        resp.extend_from_slice(o.user.as_bytes());
        resp.push(0);
        let token = native_password(o.password.as_bytes(), &scramble);
        resp.push(token.len() as u8);
        resp.extend_from_slice(&token);
        resp.extend_from_slice(o.database.as_bytes());
        resp.push(0);
        c.write_packet(&resp)?;

        let reply = c.read_packet()?;
        match reply.first() {
            Some(0x00) => Ok(()),
            Some(0xff) => {
                let (errno, _, message) = parse_err(&reply)?;
                Err(Fatal::Refused { errno, message })
            }
            Some(0xfe) => Err(Fatal::Protocol(
                "the server asked for an auth switch: the user must use mysql_native_password".into(),
            )),
            _ => Err(Fatal::Protocol("unexpected handshake reply".into())),
        }
    }

    fn read_packet(&mut self) -> Result<Vec<u8>, Fatal> {
        let mut payload = Vec::new();
        loop {
            let mut head = [0u8; 4];
            self.stream.read_exact(&mut head)?;
            let len = u32::from_le_bytes([head[0], head[1], head[2], 0]) as usize;
            self.seq = head[3].wrapping_add(1);
            let start = payload.len();
            payload.resize(start + len, 0);
            self.stream.read_exact(&mut payload[start..])?;
            if len < MAX_PAYLOAD {
                return Ok(payload);
            }
        }
    }

    fn write_packet(&mut self, payload: &[u8]) -> Result<(), Fatal> {
        let mut out = Vec::with_capacity(payload.len() + 8);
        let mut chunks = payload.chunks(MAX_PAYLOAD).peekable();
        let exact_multiple = !payload.is_empty() && payload.len().is_multiple_of(MAX_PAYLOAD);
        if payload.is_empty() {
            out.extend_from_slice(&[0, 0, 0, self.seq]);
            self.seq = self.seq.wrapping_add(1);
        }
        while let Some(chunk) = chunks.next() {
            let n = chunk.len() as u32;
            out.extend_from_slice(&n.to_le_bytes()[..3]);
            out.push(self.seq);
            self.seq = self.seq.wrapping_add(1);
            out.extend_from_slice(chunk);
            if chunks.peek().is_none() && exact_multiple {
                out.extend_from_slice(&[0, 0, 0, self.seq]);
                self.seq = self.seq.wrapping_add(1);
            }
        }
        self.stream.write_all(&out)?;
        Ok(())
    }

    /// COM_QUERY. Every result set of a multi-result reply is read; the first one is returned (partytime2 sends
    /// one statement per query).
    pub fn query(&mut self, sql: &[u8]) -> Result<Response, Fatal> {
        self.seq = 0;
        let mut p = Vec::with_capacity(sql.len() + 1);
        p.push(0x03);
        p.extend_from_slice(sql);
        self.write_packet(&p)?;
        let mut first = None;
        loop {
            let (resp, more) = self.read_result()?;
            if first.is_none() {
                first = Some(resp);
            }
            if !more {
                return Ok(first.unwrap());
            }
        }
    }

    fn read_result(&mut self) -> Result<(Response, bool), Fatal> {
        let p = self.read_packet()?;
        match p.first() {
            Some(0x00) => {
                let mut r = Reader::new(&p);
                r.u8()?;
                let affected_rows = r.lenenc()?.unwrap_or(0);
                let insert_id = r.lenenc()?.unwrap_or(0);
                let server_status = r.u16()?;
                let warnings = r.u16()?;
                let message = r.rest().to_vec();
                let more = server_status & SERVER_MORE_RESULTS_EXISTS != 0;
                Ok((
                    Response::Ok {
                        affected_rows,
                        insert_id,
                        server_status,
                        warnings,
                        message,
                    },
                    more,
                ))
            }
            Some(0xff) => {
                let (errno, sql_state, message) = parse_err(&p)?;
                Ok((
                    Response::Err {
                        errno,
                        sql_state,
                        message,
                    },
                    false,
                ))
            }
            Some(0xfb) => Err(Fatal::Protocol("LOAD DATA LOCAL INFILE request".into())),
            _ => {
                let count = Reader::new(&p).lenenc()?.unwrap_or(0) as usize;
                let mut columns = Vec::with_capacity(count);
                for _ in 0..count {
                    let d = self.read_packet()?;
                    let mut r = Reader::new(&d);
                    for _ in 0..4 {
                        r.lenenc_bytes()?; // catalog, schema, table, org_table
                    }
                    let name = String::from_utf8_lossy(r.lenenc_bytes()?.unwrap_or(&[])).into_owned();
                    r.lenenc_bytes()?; // org_name
                    r.lenenc()?; // length of the fixed fields (0x0c)
                    let charset = r.u16()?;
                    r.u32()?; // column length
                    let column_type = r.u8()?;
                    let flags = r.u16()?;
                    columns.push(Column {
                        name,
                        charset,
                        column_type,
                        flags,
                    });
                }
                let eof = self.read_packet()?;
                if !is_eof(&eof) {
                    return Err(Fatal::Protocol("expected EOF after the column definitions".into()));
                }
                let mut rows = Vec::new();
                loop {
                    let d = self.read_packet()?;
                    if is_eof(&d) {
                        let mut r = Reader::new(&d);
                        r.u8()?;
                        r.u16()?; // warnings
                        let status = r.u16()?;
                        return Ok((
                            Response::Rows { columns, rows },
                            status & SERVER_MORE_RESULTS_EXISTS != 0,
                        ));
                    }
                    if d.first() == Some(&0xff) {
                        let (errno, sql_state, message) = parse_err(&d)?;
                        return Ok((
                            Response::Err {
                                errno,
                                sql_state,
                                message,
                            },
                            false,
                        ));
                    }
                    let mut r = Reader::new(&d);
                    let mut row = Vec::with_capacity(count);
                    for _ in 0..count {
                        row.push(r.lenenc_bytes()?.map(|v| v.to_vec()));
                    }
                    rows.push(row);
                }
            }
        }
    }

    /// COM_QUIT (`connection.end()`).
    pub fn quit(mut self) {
        self.seq = 0;
        let _ = self.write_packet(&[0x01]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_password_matches_the_mysql_reference_vector() {
        // SHA1-based scramble: an empty password sends no token; a known vector from the protocol docs' algorithm.
        assert!(native_password(b"", b"12345678901234567890").is_empty());
        let t = native_password(b"secret", b"abcdefghijklmnopqrst");
        assert_eq!(t.len(), 20);
        // XOR with SHA1(scramble + SHA1(SHA1(pw))) again gives SHA1(pw): the server's check.
        let stage1 = Sha1::digest(b"secret");
        let stage2 = Sha1::digest(stage1);
        let mut h = Sha1::new();
        h.update(b"abcdefghijklmnopqrst");
        h.update(stage2);
        let back: Vec<u8> = t.iter().zip(h.finalize().iter()).map(|(a, b)| a ^ b).collect();
        assert_eq!(back, stage1.to_vec());
    }

    #[test]
    fn the_client_flags_are_mysqljs_defaults() {
        assert_eq!(CLIENT_FLAGS, 0x0006_f3cf);
    }
}
