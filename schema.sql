SET SQL_MODE = "NO_AUTO_VALUE_ON_ZERO";
SET AUTOCOMMIT = 0;
START TRANSACTION;
SET time_zone = "+00:00";

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!40101 SET @OLD_CHARACTER_SET_RESULTS=@@CHARACTER_SET_RESULTS */;
/*!40101 SET @OLD_COLLATION_CONNECTION=@@COLLATION_CONNECTION */;
/*!40101 SET NAMES utf8mb4 */;

CREATE DATABASE IF NOT EXISTS `pcapi` DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
USE `pcapi`;

CREATE TABLE `directory_apple` (
  `id` bigint NOT NULL,
  `description` varchar(512) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `itunes_id` bigint NOT NULL,
  `feed_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `artwork_url_600` varchar(768) CHARACTER SET latin1 COLLATE latin1_general_cs NOT NULL DEFAULT '',
  `dead` tinyint NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=latin1 COLLATE=latin1_general_cs COMMENT='The apple itunes podcast directory';

CREATE TABLE `newsfeeds` (
  `id` bigint NOT NULL,
  `title` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `lastcheck` int NOT NULL DEFAULT '0',
  `lastupdate` int NOT NULL DEFAULT '0',
  `lastmod` int NOT NULL DEFAULT '0',
  `createdon` int NOT NULL DEFAULT '0',
  `content` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
  `link` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `errors` int NOT NULL DEFAULT '0',
  `updated` tinyint NOT NULL DEFAULT '0',
  `pubdate` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `lasthttpstatus` int NOT NULL DEFAULT '0',
  `lastgoodhttpstatus` int NOT NULL DEFAULT '0',
  `dead` tinyint NOT NULL DEFAULT '0',
  `itunes_id` bigint DEFAULT NULL,
  `artwork_url_600` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `description` mediumtext CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL,
  `itunes_author` varchar(2048) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `itunes_owner_email` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `itunes_owner_name` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `itunes_new_feed_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin DEFAULT NULL,
  `explicit` tinyint NOT NULL DEFAULT '0',
  `image` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `itunes_type` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `type` tinyint NOT NULL DEFAULT '0',
  `generator` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `parse_errors` int NOT NULL DEFAULT '0',
  `lastparse` int NOT NULL DEFAULT '0',
  `pullnow` tinyint NOT NULL DEFAULT '0' COMMENT 'Scan this feed immediately.',
  `parsenow` tinyint NOT NULL DEFAULT '0' COMMENT 'Scan this feed immediately.',
  `newest_item_pubdate` int NOT NULL DEFAULT '0',
  `update_frequency` tinyint NOT NULL DEFAULT '0',
  `priority` tinyint NOT NULL DEFAULT '0',
  `language` varchar(8) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '' COMMENT 'Language in the feed.',
  `chash` varchar(40) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `oldest_item_pubdate` int NOT NULL DEFAULT '0',
  `item_count` int NOT NULL DEFAULT '0',
  `podcast_chapters` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `podcast_locked` tinyint NOT NULL DEFAULT '0',
  `podcast_owner` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci COMMENT='The podcast feeds';

CREATE TABLE `nfcategories` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `catid1` bigint DEFAULT NULL,
  `catid2` bigint DEFAULT NULL,
  `catid3` bigint DEFAULT NULL,
  `catid4` bigint DEFAULT NULL,
  `catid5` bigint DEFAULT NULL,
  `catid6` bigint DEFAULT NULL,
  `catid7` bigint DEFAULT NULL,
  `catid8` bigint DEFAULT NULL,
  `catid9` bigint DEFAULT NULL,
  `catid10` bigint DEFAULT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nffunding` (
  `feedid` bigint NOT NULL,
  `url` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `message` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nfguids` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `guid` varchar(36) CHARACTER SET latin1 COLLATE latin1_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nfitems` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `title` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `link` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin DEFAULT NULL,
  `description` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL,
  `guid` varchar(740) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '' COMMENT 'A unique id for this item.',
  `timestamp` bigint NOT NULL DEFAULT '0',
  `timeadded` int NOT NULL DEFAULT '0',
  `enclosure_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '' COMMENT 'Enclosure url',
  `enclosure_length` bigint NOT NULL DEFAULT '0',
  `enclosure_type` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'audio/mpeg',
  `itunes_episode` int DEFAULT NULL,
  `itunes_episode_type` varchar(12) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci DEFAULT NULL,
  `itunes_explicit` tinyint DEFAULT NULL,
  `itunes_duration` int DEFAULT NULL,
  `image` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `purge` tinyint NOT NULL DEFAULT '0',
  `itunes_season` int NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=latin1 COMMENT='Holds all the news feed items.';

CREATE TABLE `nfitem_chapters` (
  `itemid` bigint NOT NULL,
  `url` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `type` tinyint NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;

CREATE TABLE `nfitem_persons` (
  `id` bigint UNSIGNED NOT NULL,
  `itemid` bigint NOT NULL,
  `name` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `role` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'host',
  `grp` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'cast',
  `img` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `href` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;

CREATE TABLE `nfitem_socialinteract` (
  `id` bigint NOT NULL,
  `itemid` bigint NOT NULL,
  `uri` varchar(760) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `protocol` tinyint NOT NULL DEFAULT '0',
  `accountId` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `accountUrl` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `priority` int NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci COMMENT='Transcripts for newsfeed items.';

CREATE TABLE `nfitem_soundbites` (
  `itemid` bigint NOT NULL,
  `title` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `start_time` int NOT NULL DEFAULT '0',
  `duration` int NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;

CREATE TABLE `nfitem_transcripts` (
  `itemid` bigint NOT NULL,
  `url` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `type` tinyint NOT NULL DEFAULT '0',
  `language` varchar(40) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci COMMENT='Transcripts for newsfeed items.';

CREATE TABLE `nfitem_value` (
  `itemid` bigint NOT NULL,
  `value_block` text CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
  `type` tinyint NOT NULL DEFAULT '0' COMMENT '0=lightning',
  `createdon` int NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nfitem_valuetimesplits` (
  `id` bigint NOT NULL,
  `itemid` bigint NOT NULL,
  `start_time` int NOT NULL,
  `duration` int NOT NULL,
  `remote_start_time` int NOT NULL DEFAULT '0',
  `remote_percentage` int NOT NULL DEFAULT '100',
  `feed_guid` varchar(40) CHARACTER SET latin1 COLLATE latin1_general_ci NOT NULL DEFAULT '',
  `feed_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `item_guid` varchar(740) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
  `medium` varchar(36) CHARACTER SET latin1 COLLATE latin1_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nfliveitems` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `title` varchar(1024) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `link` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin DEFAULT NULL,
  `description` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL,
  `guid` varchar(740) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '' COMMENT 'A unique id for this item.',
  `timestamp` bigint NOT NULL DEFAULT '0',
  `timeadded` int NOT NULL DEFAULT '0',
  `enclosure_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '' COMMENT 'Enclosure url',
  `enclosure_length` bigint NOT NULL DEFAULT '0',
  `enclosure_type` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'audio/mpeg',
  `itunes_explicit` tinyint DEFAULT NULL,
  `image` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `purge` tinyint NOT NULL DEFAULT '0',
  `start_time` int NOT NULL DEFAULT '0',
  `end_time` int NOT NULL DEFAULT '0',
  `status` tinyint NOT NULL DEFAULT '0' COMMENT '0=pending, 1=live, 2=ended',
  `content_link` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=latin1 COMMENT='Holds all the news feed items.';

CREATE TABLE `nflocations` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `rel` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'subject',
  `locale` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `osm` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `country` varchar(2) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `latlon` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci COMMENT='Location tags for newsfeeds';

CREATE TABLE `nfmediums` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `medium` varchar(36) CHARACTER SET latin1 COLLATE latin1_general_ci NOT NULL DEFAULT 'podcast'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `nfpersons` (
  `id` bigint UNSIGNED NOT NULL,
  `feedid` bigint NOT NULL,
  `name` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `role` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'host',
  `grp` varchar(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT 'cast',
  `img` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT '',
  `href` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci COMMENT='Persons listed in feeds';

CREATE TABLE `nfpodrolls` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `feed_guid` varchar(36) CHARACTER SET latin1 COLLATE latin1_general_ci DEFAULT NULL,
  `feed_url` varchar(768) CHARACTER SET latin1 COLLATE latin1_bin DEFAULT NULL,
  `item_guid` varchar(740) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
  `medium` varchar(36) CHARACTER SET latin1 COLLATE latin1_general_ci DEFAULT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci COMMENT='Holds remote items';

CREATE TABLE `nfvalue` (
  `feedid` bigint NOT NULL,
  `value_block` text CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
  `type` tinyint NOT NULL DEFAULT '0' COMMENT '0=lightning',
  `createdon` int NOT NULL DEFAULT '0'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `pubsub` (
  `id` bigint NOT NULL,
  `feedid` bigint NOT NULL,
  `hub_url` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT '',
  `self_url` varchar(768) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

ALTER TABLE `directory_apple`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `itunes_id` (`itunes_id`),
  ADD KEY `description` (`description`),
  ADD KEY `feed_url` (`feed_url`);

ALTER TABLE `newsfeeds`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `url` (`url`),
  ADD KEY `title` (`title`),
  ADD KEY `itunes_id` (`itunes_id`),
  ADD KEY `updated` (`updated`),
  ADD KEY `errors` (`errors`),
  ADD KEY `lasthttpstatus` (`lasthttpstatus`),
  ADD KEY `lastgoodhttpstatus` (`lastgoodhttpstatus`),
  ADD KEY `dead` (`dead`),
  ADD KEY `lastcheck` (`lastcheck`),
  ADD KEY `lastupdate` (`lastupdate`),
  ADD KEY `pullnow` (`pullnow`),
  ADD KEY `parsenow` (`parsenow`),
  ADD KEY `newest_item_pubdate` (`newest_item_pubdate`),
  ADD KEY `update_frequency` (`update_frequency`),
  ADD KEY `language` (`language`),
  ADD KEY `priority` (`priority`),
  ADD KEY `chash` (`chash`),
  ADD KEY `item_count` (`item_count`),
  ADD KEY `podcast_locked` (`podcast_locked`),
  ADD KEY `podcast_owner` (`podcast_owner`),
  ADD KEY `poll_queue_freq` (`dead`,`update_frequency`,`pullnow`,`lastcheck`,`priority`),
  ADD KEY `poll_queue_pullnow` (`dead`,`pullnow` DESC,`lastcheck`);

ALTER TABLE `nfcategories`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid` (`feedid`),
  ADD KEY `catid1` (`catid1`),
  ADD KEY `catid2` (`catid2`),
  ADD KEY `catid3` (`catid3`),
  ADD KEY `catid4` (`catid4`),
  ADD KEY `catid5` (`catid5`),
  ADD KEY `catid6` (`catid6`),
  ADD KEY `catid7` (`catid7`),
  ADD KEY `catid8` (`catid8`),
  ADD KEY `catid9` (`catid9`),
  ADD KEY `catid10` (`catid10`);

ALTER TABLE `nffunding`
  ADD PRIMARY KEY (`feedid`) USING BTREE,
  ADD KEY `url` (`url`) USING BTREE;

ALTER TABLE `nfguids`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid` (`feedid`),
  ADD KEY `guid` (`guid`) USING BTREE;

ALTER TABLE `nfitems`
  ADD PRIMARY KEY (`id`) USING BTREE,
  ADD UNIQUE KEY `feedid_2` (`feedid`,`guid`) USING BTREE,
  ADD KEY `timeadded` (`timeadded`),
  ADD KEY `feedid` (`feedid`),
  ADD KEY `timestamp` (`timestamp`),
  ADD KEY `purgeable` (`purge`);

ALTER TABLE `nfitem_chapters`
  ADD PRIMARY KEY (`itemid`),
  ADD KEY `type` (`type`);

ALTER TABLE `nfitem_persons`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `itemid_2` (`itemid`,`name`,`href`),
  ADD KEY `itemid` (`itemid`) USING BTREE,
  ADD KEY `href` (`href`),
  ADD KEY `grp` (`grp`),
  ADD KEY `role` (`role`),
  ADD KEY `name` (`name`);

ALTER TABLE `nfitem_socialinteract`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `itemid_2` (`itemid`,`uri`),
  ADD KEY `priority` (`priority`),
  ADD KEY `itemid` (`itemid`),
  ADD KEY `protocol` (`protocol`),
  ADD KEY `accountId` (`accountId`);

ALTER TABLE `nfitem_soundbites`
  ADD UNIQUE KEY `itemid_2` (`itemid`,`title`,`start_time`,`duration`),
  ADD KEY `itemid` (`itemid`) USING BTREE,
  ADD KEY `duration` (`duration`);

ALTER TABLE `nfitem_transcripts`
  ADD UNIQUE KEY `itemid_2` (`itemid`,`type`,`language`),
  ADD KEY `type` (`type`),
  ADD KEY `language` (`language`),
  ADD KEY `itemid` (`itemid`) USING BTREE;

ALTER TABLE `nfitem_value`
  ADD PRIMARY KEY (`itemid`) USING BTREE,
  ADD KEY `type` (`type`),
  ADD KEY `createdon` (`createdon`);

ALTER TABLE `nfitem_valuetimesplits`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `itemid_2` (`itemid`,`start_time`,`duration`),
  ADD KEY `itemid` (`itemid`),
  ADD KEY `feed_guid` (`feed_guid`),
  ADD KEY `medium` (`medium`);

ALTER TABLE `nfliveitems`
  ADD PRIMARY KEY (`id`) USING BTREE,
  ADD UNIQUE KEY `feedid_2` (`feedid`,`guid`) USING BTREE,
  ADD KEY `timeadded` (`timeadded`),
  ADD KEY `feedid` (`feedid`),
  ADD KEY `timestamp` (`timestamp`),
  ADD KEY `purgeable` (`purge`),
  ADD KEY `startTime` (`start_time`),
  ADD KEY `status` (`status`);

ALTER TABLE `nflocations`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid_rel` (`feedid`,`rel`);

ALTER TABLE `nfmediums`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid` (`feedid`),
  ADD KEY `medium` (`medium`) USING BTREE;

ALTER TABLE `nfpersons`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid_name_href` (`feedid`,`name`,`href`),
  ADD KEY `feedid` (`feedid`) USING BTREE,
  ADD KEY `name` (`name`),
  ADD KEY `role` (`role`),
  ADD KEY `grp` (`grp`);

ALTER TABLE `nfpodrolls`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid_2` (`feedid`,`feed_guid`,`item_guid`) USING BTREE,
  ADD KEY `feedid` (`feedid`),
  ADD KEY `feed_guid` (`feed_guid`),
  ADD KEY `item_guid` (`item_guid`),
  ADD KEY `medium` (`medium`);

ALTER TABLE `nfvalue`
  ADD PRIMARY KEY (`feedid`),
  ADD KEY `type` (`type`),
  ADD KEY `createdon` (`createdon`);

ALTER TABLE `pubsub`
  ADD PRIMARY KEY (`id`),
  ADD UNIQUE KEY `feedid` (`feedid`),
  ADD KEY `sub_url` (`hub_url`);

ALTER TABLE `directory_apple`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `newsfeeds`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfcategories`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfguids`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfitems`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfitem_persons`
  MODIFY `id` bigint UNSIGNED NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfitem_socialinteract`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfitem_valuetimesplits`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfliveitems`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nflocations`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfmediums`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfpersons`
  MODIFY `id` bigint UNSIGNED NOT NULL AUTO_INCREMENT;

ALTER TABLE `nfpodrolls`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `pubsub`
  MODIFY `id` bigint NOT NULL AUTO_INCREMENT;

ALTER TABLE `newsfeeds`
  ADD CONSTRAINT `newsfeeds_ibfk_3` FOREIGN KEY (`itunes_id`) REFERENCES `directory_apple` (`itunes_id`) ON DELETE SET NULL ON UPDATE CASCADE;

ALTER TABLE `nfcategories`
  ADD CONSTRAINT `nfcategories_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nffunding`
  ADD CONSTRAINT `nffunding_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfguids`
  ADD CONSTRAINT `nfguids_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitems`
  ADD CONSTRAINT `nfitems_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_chapters`
  ADD CONSTRAINT `nfitem_chapters_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_persons`
  ADD CONSTRAINT `nfitem_persons_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_socialinteract`
  ADD CONSTRAINT `nfitem_socialinteract_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_soundbites`
  ADD CONSTRAINT `nfitem_soundbites_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_transcripts`
  ADD CONSTRAINT `nfitem_transcripts_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_value`
  ADD CONSTRAINT `nfitem_value_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfitem_valuetimesplits`
  ADD CONSTRAINT `nfitem_valuetimesplits_ibfk_1` FOREIGN KEY (`itemid`) REFERENCES `nfitems` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfliveitems`
  ADD CONSTRAINT `nfliveitems_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nflocations`
  ADD CONSTRAINT `nflocations_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfmediums`
  ADD CONSTRAINT `nfmediums_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfpodrolls`
  ADD CONSTRAINT `nfpodrolls_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `nfvalue`
  ADD CONSTRAINT `nfvalue_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `pubsub`
  ADD CONSTRAINT `pubsub_ibfk_1` FOREIGN KEY (`feedid`) REFERENCES `newsfeeds` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
COMMIT;

/*!40101 SET CHARACTER_SET_CLIENT=@OLD_CHARACTER_SET_CLIENT */;
/*!40101 SET CHARACTER_SET_RESULTS=@OLD_CHARACTER_SET_RESULTS */;
/*!40101 SET COLLATION_CONNECTION=@OLD_COLLATION_CONNECTION */;
