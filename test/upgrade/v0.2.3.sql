-- Banco deixado pela v0.2.3, com dado inventado.
-- Gerado por `bun run db:fixture`. Não editar nem regenerar.
PRAGMA foreign_keys=OFF;
BEGIN;
CREATE TABLE "__drizzle_migrations" (
				id SERIAL PRIMARY KEY,
				hash text NOT NULL,
				created_at numeric
			);
CREATE TABLE `event_log` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`entry_id` integer NOT NULL,
	`type` text NOT NULL,
	`delta` integer,
	`previous_value` text,
	`new_value` text,
	`origin` text DEFAULT 'manual' NOT NULL,
	`occurred_at` integer NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`entry_id`) REFERENCES `entries`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `pile_entries` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`pile_id` integer NOT NULL,
	`entry_id` integer NOT NULL,
	`position` real NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`pile_id`) REFERENCES `piles`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`entry_id`) REFERENCES `entries`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `piles` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`user_id` integer NOT NULL,
	`name` text NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`updated_at` integer DEFAULT (unixepoch()) NOT NULL, `description` text, `cover` blob, `cover_type` text, `remove_when_completed` integer DEFAULT false NOT NULL, `pinned_at` integer,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `users` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`username` text NOT NULL,
	`password_hash` text NOT NULL,
	`is_admin` integer DEFAULT false NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL
);
CREATE TABLE `sessions` (
	`id` text PRIMARY KEY NOT NULL,
	`user_id` integer NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `settings` (
	`id` integer PRIMARY KEY NOT NULL,
	`session_secret` text NOT NULL,
	`registration_open` integer DEFAULT false NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL
, `instance_language` text DEFAULT 'en' NOT NULL, `instance_setup_at` integer, `bind_host` text, `update_check_enabled` integer DEFAULT true NOT NULL, `update_checked_at` integer, `update_latest_version` text, `update_latest_url` text);
CREATE TABLE `home_widgets` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`user_id` integer NOT NULL,
	`type` text NOT NULL,
	`filter` text DEFAULT '{}' NOT NULL,
	`item_count` integer,
	`x` integer DEFAULT 0 NOT NULL,
	`y` integer DEFAULT 0 NOT NULL,
	`w` integer DEFAULT 4 NOT NULL,
	`h` integer DEFAULT 4 NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`updated_at` integer DEFAULT (unixepoch()) NOT NULL, `title` text,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `widget_entry_order` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`widget_id` integer NOT NULL,
	`entry_id` integer NOT NULL,
	`position` real NOT NULL,
	FOREIGN KEY (`widget_id`) REFERENCES `home_widgets`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`entry_id`) REFERENCES `entries`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `widget_piles` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`widget_id` integer NOT NULL,
	`pile_id` integer NOT NULL,
	FOREIGN KEY (`widget_id`) REFERENCES `home_widgets`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`pile_id`) REFERENCES `piles`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `media_type_names` (
	`media_type_id` integer NOT NULL,
	`locale` text NOT NULL,
	`name` text NOT NULL,
	`plural` text NOT NULL,
	`progress_unit` text,
	PRIMARY KEY(`media_type_id`, `locale`),
	FOREIGN KEY (`media_type_id`) REFERENCES `media_types`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE `media_types` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`slug` text NOT NULL,
	`icon` text NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`updated_at` integer DEFAULT (unixepoch()) NOT NULL
, `default_provider_slug` text REFERENCES providers(slug), `counts_progress` integer DEFAULT true NOT NULL, `tracks_time` integer DEFAULT false NOT NULL);
CREATE TABLE "entries" (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`user_id` integer NOT NULL,
	`media_type` text NOT NULL,
	`title` text NOT NULL,
	`status` text DEFAULT 'planned' NOT NULL,
	`rating` real,
	`notes` text,
	`progress` integer DEFAULT 0 NOT NULL,
	`total` integer,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`updated_at` integer DEFAULT (unixepoch()) NOT NULL, `primary_provider` text
  REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE restrict, `time_spent` integer,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`media_type`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE restrict
);
CREATE TABLE `media_type_providers` (
	`media_type_slug` text NOT NULL,
	`provider_slug` text NOT NULL, `search_path` text, `field_map` text, `units_path` text, `unit_map` text, `detail_path` text, `detail_field_map` text, `search_body` text, `detail_body` text, `provider_type_token` text, `relations_path` text,
	PRIMARY KEY(`media_type_slug`, `provider_slug`),
	FOREIGN KEY (`media_type_slug`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE cascade,
	FOREIGN KEY (`provider_slug`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE cascade
);
CREATE TABLE `providers` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`slug` text NOT NULL,
	`name` text NOT NULL,
	`base_url` text NOT NULL,
	`attribution` text,
	`auth` text NOT NULL,
	`endpoints` text NOT NULL,
	`field_map` text NOT NULL,
	`credentials` text DEFAULT '[]' NOT NULL,
	`options` text DEFAULT '[]' NOT NULL,
	`credential_values` text DEFAULT '{}' NOT NULL,
	`option_values` text DEFAULT '{}' NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`updated_at` integer DEFAULT (unixepoch()) NOT NULL
, `art_template` text, `rate_limit` text, `timeout_ms` integer DEFAULT 10000 NOT NULL);
CREATE TABLE `provider_cache` (
	`provider_slug` text NOT NULL,
	`request_key` text NOT NULL,
	`body` text NOT NULL,
	`fetched_at` integer DEFAULT (unixepoch()) NOT NULL,
	`expires_at` integer NOT NULL,
	PRIMARY KEY(`provider_slug`, `request_key`),
	FOREIGN KEY (`provider_slug`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE cascade
);
CREATE TABLE `hidden_media_types` (
	`user_id` integer NOT NULL,
	`media_type_slug` text NOT NULL,
	PRIMARY KEY(`user_id`, `media_type_slug`),
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`media_type_slug`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE cascade
);
CREATE TABLE `notifications` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`user_id` integer,
	`audience` text NOT NULL,
	`severity` text NOT NULL,
	`kind` text NOT NULL,
	`params` text DEFAULT '{}' NOT NULL,
	`dedupe_key` text,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	`read_at` integer,
	`dismissed_at` integer,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade
);
CREATE TABLE "external_ids" (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`entry_id` integer NOT NULL,
	`provider` text NOT NULL,
	`external_id` text NOT NULL,
	`media_type` text NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`entry_id`) REFERENCES `entries`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`provider`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE restrict,
	FOREIGN KEY (`media_type`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE restrict
);
CREATE TABLE "art_cache" (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`provider` text NOT NULL,
	`external_id` text NOT NULL,
	`media_type` text NOT NULL,
	`file_name` text NOT NULL,
	`content_type` text NOT NULL,
	`bytes` integer NOT NULL,
	`last_used_at` integer DEFAULT (unixepoch()) NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`provider`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE cascade,
	FOREIGN KEY (`media_type`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE restrict
);
CREATE TABLE `title_snapshots` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`provider` text NOT NULL,
	`external_id` text NOT NULL,
	`media_type` text NOT NULL,
	`title` text NOT NULL,
	`year` integer,
	`synopsis` text,
	`art` text,
	`total` integer,
	`subtype` text,
	`score` real,
	`votes` integer,
	`fetched_at` integer DEFAULT (unixepoch()) NOT NULL,
	`created_at` integer DEFAULT (unixepoch()) NOT NULL,
	FOREIGN KEY (`provider`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE cascade,
	FOREIGN KEY (`media_type`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE restrict
);
CREATE TABLE `preferred_search_sources` (
	`user_id` integer NOT NULL,
	`media_type_slug` text NOT NULL,
	`provider_slug` text NOT NULL,
	PRIMARY KEY(`user_id`, `media_type_slug`),
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade,
	FOREIGN KEY (`media_type_slug`) REFERENCES `media_types`(`slug`) ON UPDATE cascade ON DELETE cascade,
	FOREIGN KEY (`provider_slug`) REFERENCES `providers`(`slug`) ON UPDATE cascade ON DELETE cascade
);
CREATE TABLE "import_jobs" (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`user_id` integer NOT NULL,
	`kind` text DEFAULT 'import' NOT NULL,
	`source` text,
	`mode` text NOT NULL,
	`status` text NOT NULL,
	`cancel_requested_at` integer,
	`total` integer,
	`processed` integer DEFAULT 0 NOT NULL,
	`added` integer DEFAULT 0 NOT NULL,
	`skipped` integer DEFAULT 0 NOT NULL,
	`updated` integer DEFAULT 0 NOT NULL,
	`unmatched` integer DEFAULT 0 NOT NULL,
	`problem_count` integer DEFAULT 0 NOT NULL,
	`problems` text DEFAULT '[]' NOT NULL,
	`error_kind` text,
	`error_params` text DEFAULT '{}' NOT NULL,
	`started_at` integer DEFAULT (unixepoch()) NOT NULL,
	`finished_at` integer, `dismissed_at` integer,
	FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON UPDATE no action ON DELETE cascade
);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'78c7ab35210742701acb0f742c801bcb6489786050beae3bc55a0dfef6b5e01d',1787600782754);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'9fc447cb31ca2ff58dadf52eb7468e5d390d274f11b5a1a7a72f89ad2de73e77',1787602762896);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'e28b5873d33d702aa0479c839ff0a7cc7f41ee0302e15421c657859a0e844bed',1787916238646);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'24306889550a260c7fa7ab8bab6a2dac32376f1c2c4bcfe0f5eabca74e1609e0',1787986032355);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'bfc1b08464f212bfe51f2b1163d512630b95a2e07fe6849899579302c2db9499',1788126030585);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'dc689e62d398c556ceadd0dc94aa294245bab9bf23d126155c78adcab437bb77',1788149483799);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'0e0fe637b5aab548a52a2ba14f389ac1c466abec38d77ecdacbde301909f5878',1788160022506);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'2e9b8c0f1342f73cc9a7ed1b0dc20dd9f4bf0e80d14e401cdd5c53fb61bdf02c',1788214794475);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'7f778b6d2b62a9c78e60a260cf7cdaab5d19746a5b0ff116d11c0c7b1b0d7d21',1788225077699);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'58f0a4ab1cbe044c198a1688eb127d61453238324db387d65d1c2efd22562fd9',1788233490605);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'a9aa907f23c258bb8decbc3885f69d23da3e2736b0e2e8585358874d8c83352a',1788245538386);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'eaf7d418458f52dcac5eb7d5ff177354d50227399cb26c0531faac16e20a9f73',1788293844485);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'7540ab81eea47c7d9c49265bbdbde9c085cc1075598d021e5b10556ef507c2d1',1788304868103);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'acf8b3b743b5082a10e69a8604751757d9ee911a0f2014f467e52c922a81862f',1788305483682);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'dc73f5f830e9a4c3e14041bc883837ae0244c1c575a86a775ec0ea17678b724c',1788312080354);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'ec78c78f2b75d82d1a3709d0a0e23959cd24548a414edc1b83acd9ed466946ec',1788312400947);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'66bf64c8ca8f0cd013aa2717d8304cfe2b135247ce2db1d70501f3caf21c1da9',1788312785836);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'4e7cb13c45d9b2e5d73a40aeb5f2fbbe213ab0207c7a07a02a2e7e561caadb8f',1788313310523);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'6dec428de402a35b5cc1cc4a1512a9672be7cfec3522eaf0fd652c59a7acce7d',1788317389514);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'e3ed1b1b98cf84d57431d48b62c08d3cc96b78900fe7e8766445236158d727c2',1788318101335);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'a667760b955a55cafe0a10da59956798f305d5a2a5a48e245255c481d940cf75',1788318357798);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'79f48f4b1c3e43d091d12dc3c7e908c6ee5f9debef53b295ff264e983105d06d',1788326557686);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'83274b5846b192540e778e2c11a21dd145d70be5b61b776026746f1b2f1c6c2a',1788328100000);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'f0bb86665bb3ffcd47ca6fdfc0c41fb28ded914adca1566612822b222d686ada',1788330824090);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'4b5b800d3b92ec9d2b63e32b4d2aa1866efd6270c141609cead9c4854b3b41eb',1788334816902);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'91ecff72b2e003b87f77d6af6a371b28ba47f257043aa584beb1ffe62cc7b3c0',1788334817902);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'202ae646cf6b755d70b46eb8313b54ab8b932beb3cb4301469d25e255db7709e',1788334818902);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'7af5922e9dc654b0a6726bbb705345150424297fa2f024e0fe3436e89ca66642',1788334819902);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'17f669b852eab91f3ebeed93412b179cba0844590b776eefb722c8d8f43508ce',1788368445405);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'a753ea482499ca5083b41843b9cb8e9da46f344451bb6252ef12e68bd4c949e8',1788368446405);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'cd52d89cc46471deca3af5e0d97b3344f8133ad13b9d234811eb5bc51f1ece3d',1788372660705);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'07d5482f0d721d13cad0a027f51a6b806df9cc4a7c87db325f8966e9a48e2477',1788419706963);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'db5cdc4190882b97f5190f62c55258b261e732e7dcf4db5e64f01a0a20fc13d4',1788474406961);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'3932b87e961aa77952917190d81556507c942c7f7f6fd5fe19ed72dc551b88ab',1788558386510);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'be81def330e9cd991a5162da05c0e8f0dbd6be95fe641933aec63b25c5f00e7a',1788646718075);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'0829b2cd778d892956ecd30424eb3a7659b642cb4fe4a242fed96cfc9e07f519',1788683650723);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'158c32fbc4a156958d69cc50a33d647c03805c3a0a7108a588d7d88b6a55460c',1788763676162);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'d9bc19768d4eefd6cf9596914e900bbc72a9d109a2f3598aabe41e4e0505653d',1788765681936);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'8064f49c3d02045cdc8e995ca3d863a8b7ce7cf186e27e84dba9ada39c71b396',1788769280665);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'7306b4b8826f6f04ef6a2ccf5828b6cf4379fd5cc8e6c2eb56e4484245fbbb3d',1788807612168);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'667ab6b52ffa074152eb61ef9c6f701c20cb9b6b6597799726cb1116ed221ba6',1788807999987);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'01c724f21b54348e383c89a054ad805f5fef50f43d254b7451ec1187f11281f0',1788814580442);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'f788101464bfe0ce579b675961a7a87ca27c3ce94b2cd66ed3a9d7ef475c2f5c',1788816265948);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'b235b164f50d2f5cbc2d62cd5f95263892ff73abbbfa287ecf6e04721e5eed92',1788823944852);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'cf1fcbe736777f8cada4825188e4c26df9fe1e6e5b173159de64718ed50e368d',1788826597712);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'63386bcdd915aa68f62d79ab39c6cfb08888ecd161148b02d118c641d213dae7',1788829349118);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'9e4c56ea64d31ea9e149c3a520c2c58b0d7536266b6fdda244da25a4452f42cb',1788849846046);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'ce4dba96f819718aba20c519cec198b291ec4b534235a05972c5a604fbe4bb5f',1789019307551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'a54f251117b85aa5bb39eeedadbda14a81bea309800a3cdfb37b5b7ff6f18921',1789105707551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'86f8fa680410dab975621a3f5b343aa32bad51a8b629d731f5a6f9de63391e9c',1789192107551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'5ce15cf90a669d5694c8d801d487ab278628b8e7fe702ed52a1f52c4c961e588',1789278507551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'e8b099145a91afcf44fe59223e006db63cf11c2c9011a35108dccaaa3cc6bbea',1789364907551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'78d7361851ea5f3932392b6865397fa8488fef42d4178d6ee4003d11fe2c2c7a',1789451307551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'738a93825f96cbca723eb8536d9947bf531c6e7997ac8d82d8816d12b442dd72',1789537707551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'1a55265694371a4eb8c68cf42ea5e8f72bdeeb06236f6f57d8a6be9a74380e52',1789624107551);
INSERT INTO "__drizzle_migrations" VALUES(NULL,'3e749918274f1b4eb84220409167a11a7a17265a106f997aafdeec1bdc9374a8',1789710507551);
INSERT INTO "event_log" VALUES(1,1,'progress_delta',12,NULL,NULL,'manual',1798246731,1798246731);
INSERT INTO "event_log" VALUES(2,1,'progress_delta',-2,NULL,NULL,'manual',1798246731,1798246731);
INSERT INTO "event_log" VALUES(3,4,'progress_delta',120,NULL,NULL,'manual',1798246731,1798246731);
INSERT INTO "event_log" VALUES(4,7,'progress_delta',40,NULL,NULL,'import',1798246731,1798246731);
INSERT INTO "pile_entries" VALUES(1,1,1,0.0,1798246731);
INSERT INTO "pile_entries" VALUES(2,2,1,0.0,1798246731);
INSERT INTO "pile_entries" VALUES(3,1,2,1.0,1798246731);
INSERT INTO "pile_entries" VALUES(4,1,3,-1.0,1798246731);
INSERT INTO "piles" VALUES(1,1,'Para a noite',1798246731,1798246731,'Curtas,
com "aspas" e d''água',X'89504E470D0A1A0A0000000D49484452000000010000000108060000001F15C4890000000D4944415478DA6364F8CF500F00038601805A347D6B0000000049454E44AE426082','image/png',0,NULL);
INSERT INTO "piles" VALUES(2,1,'Fila',1798246731,1798246731,NULL,NULL,NULL,1,1798246731);
INSERT INTO "users" VALUES(1,'ana','0e2b3ebac69a7d11c6f382b7b46638fe:dc4ea83fbd593425ed9dfe7e7ed7796ac382903a7b0e6c9632a8b4e5d8c5608b091fae134d1a1282e04dc237f4dfccd0e6192b970c758a879cd46f7c2bcc1389',1,1798246731);
INSERT INTO "users" VALUES(2,'bia','sem-login',0,1798246731);
INSERT INTO "sessions" VALUES('caf5bceecf3faf28b0257c143208e43c982d93df85bab1f3b1500e26ad68f677',1,1798246731);
INSERT INTO "settings" VALUES(1,'5bbccbb20123dcce08da43b9f17ed65a6bdfa12fbe0555a292ec8e98da12d4d5',0,1798246731,'pt-BR',1798246731,NULL,1,1798246731,NULL,NULL);
INSERT INTO "home_widgets" VALUES(1,1,'grid','{"mediaType":["tv","anime"],"status":["watching","on-hold"]}',6,0,0,4,4,1798246731,1798246731,'Agora');
INSERT INTO "home_widgets" VALUES(2,1,'stats','{}',NULL,0,4,4,4,1798246731,1798246731,NULL);
INSERT INTO "widget_entry_order" VALUES(1,1,3,0.0);
INSERT INTO "widget_entry_order" VALUES(2,1,1,1.0);
INSERT INTO "widget_piles" VALUES(1,1,1);
INSERT INTO "media_type_names" VALUES(1,'en','Movie','Movies',NULL);
INSERT INTO "media_type_names" VALUES(1,'pt-BR','Filme','Filmes',NULL);
INSERT INTO "media_type_names" VALUES(2,'en','Series','Series','Episodes');
INSERT INTO "media_type_names" VALUES(2,'pt-BR','Série','Séries','Episódios');
INSERT INTO "media_type_names" VALUES(4,'en','Manga','Manga','Chapters');
INSERT INTO "media_type_names" VALUES(4,'pt-BR','Mangá','Mangás','Capítulos');
INSERT INTO "media_type_names" VALUES(5,'en','Game','Games',NULL);
INSERT INTO "media_type_names" VALUES(5,'pt-BR','Jogo','Jogos',NULL);
INSERT INTO "media_type_names" VALUES(6,'en','Book','Books',NULL);
INSERT INTO "media_type_names" VALUES(6,'pt-BR','Livro','Livros',NULL);
INSERT INTO "media_type_names" VALUES(3,'en','Cartoon','Cartoons','Parts');
INSERT INTO "media_type_names" VALUES(3,'pt-BR','Desenho','Desenhos','Partes');
INSERT INTO "media_type_names" VALUES(7,'en','Podcast','Podcasts','Episodes');
INSERT INTO "media_types" VALUES(1,'movie','clapperboard',1798246731,1798246731,NULL,0,0);
INSERT INTO "media_types" VALUES(2,'tv','monitor',1798246731,1798246731,NULL,1,0);
INSERT INTO "media_types" VALUES(3,'anime','sparkles',1798246731,1798246731,'kitsu',1,0);
INSERT INTO "media_types" VALUES(4,'manga','message-square',1798246731,1798246731,'anilist',1,0);
INSERT INTO "media_types" VALUES(5,'game','gamepad-2',1798246731,1798246731,'igdb',1,0);
INSERT INTO "media_types" VALUES(6,'book','book-open',1798246731,1798246731,NULL,0,0);
INSERT INTO "media_types" VALUES(7,'podcast','mic',1798246731,1798246731,NULL,1,0);
INSERT INTO "entries" VALUES(1,1,'tv','Faróis do Sul','watching',NULL,NULL,10,24,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(2,1,'movie','Um Trem às Seis','completed',8.5,'Rever.
A cena do "túnel" 🚂',0,NULL,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(3,1,'anime','Vento de Papel','on-hold',NULL,NULL,0,NULL,1798246731,1798246731,'mal',NULL);
INSERT INTO "entries" VALUES(4,1,'book','O Relojoeiro','planned',NULL,NULL,120,300,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(5,1,'game','Porto Baixo','planned',NULL,NULL,0,NULL,1798246731,1798246731,NULL,150);
INSERT INTO "entries" VALUES(6,1,'podcast','Rádio Quintal','dropped',NULL,NULL,0,NULL,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(7,1,'manga','Casa de Sal','watching',NULL,NULL,40,NULL,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(8,1,'manga','Sem Fonte','planned',NULL,NULL,0,NULL,1798246731,1798246731,NULL,NULL);
INSERT INTO "entries" VALUES(9,2,'tv','Da Outra Conta','planned',NULL,NULL,3,NULL,1798246731,1798246731,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('movie','tmdb','/search/movie','{"externalId":"id","title":"title","year":"release_date","art":"poster_path","synopsis":"overview","score":"vote_average","votes":"vote_count","links":[{"label":"TMDB","path":"id","template":"https://www.themoviedb.org/movie/{id}"},{"label":"IMDb","path":"external_ids.imdb_id","template":"https://www.imdb.com/title/{id}/"},{"label":"Wikidata","path":"external_ids.wikidata_id","template":"https://www.wikidata.org/wiki/{id}"}],"recommendations":{"path":"recommendations.results","id":"id","title":"title","art":"poster_path","year":"release_date"}}',NULL,NULL,'/movie/{id}',NULL,NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('tv','tmdb','/search/tv','{"externalId":"id","title":"name","year":"first_air_date","total":"number_of_episodes","art":"poster_path","synopsis":"overview","score":"vote_average","votes":"vote_count","links":[{"label":"TMDB","path":"id","template":"https://www.themoviedb.org/tv/{id}"},{"label":"IMDb","path":"external_ids.imdb_id","template":"https://www.imdb.com/title/{id}/"},{"label":"Wikidata","path":"external_ids.wikidata_id","template":"https://www.wikidata.org/wiki/{id}"}],"unitGroups":{"path":"seasons","number":"season_number","name":"name","count":"episode_count","art":"poster_path","label":"Seasons"},"recommendations":{"path":"recommendations.results","id":"id","title":"name","art":"poster_path","year":"first_air_date"}}','/tv/{id}/season/{group}','{"number":"episode_number","title":"name","synopsis":"overview","art":"still_path","date":"air_date","runtime":"runtime"}','/tv/{id}',NULL,NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('book','openlibrary',NULL,NULL,NULL,NULL,NULL,'{"externalId":"key","title":"title","art":"covers.0","synopsis":["description","description.value"],"links":[{"label":"Open Library","path":"key","template":"https://openlibrary.org{id}"}]}',NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('anime','jikan',NULL,NULL,'/anime/{id}/episodes','{"number":"mal_id","title":"title","date":"aired"}','/anime/{id}','{"externalId":"data.mal_id","title":"data.title","year":"data.year","total":"data.episodes","art":"data.images.jpg.image_url","synopsis":"data.synopsis","subtype":"data.type","score":"data.score","votes":"data.scored_by","links":[{"label":"MyAnimeList","path":"data.url"}]}',NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('manga','jikan','/manga','{"externalId":"mal_id","title":"title","year":"published.prop.from.year","total":"chapters","art":"images.jpg.image_url","synopsis":"synopsis","subtype":"type","score":"score","votes":"scored_by"}',NULL,NULL,'/manga/{id}','{"externalId":"data.mal_id","title":"data.title","year":"data.published.prop.from.year","total":"data.chapters","art":"data.images.jpg.image_url","synopsis":"data.synopsis","subtype":"data.type","score":"data.score","votes":"data.scored_by","links":[{"label":"MyAnimeList","path":"data.url"}]}',NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('anime','kitsu','/anime','{"externalId":"id","title":"attributes.canonicalTitle","year":"attributes.startDate","total":"attributes.episodeCount","art":"attributes.posterImage.medium","synopsis":"attributes.synopsis","subtype":"attributes.subtype"}','/anime/{id}/episodes?page[limit]=20','{"number":"attributes.number","title":"attributes.canonicalTitle","synopsis":"attributes.synopsis","art":"attributes.thumbnail.original","date":"attributes.airdate","runtime":"attributes.length"}','/anime/{id}','{"externalId":"data.id","title":"data.attributes.canonicalTitle","year":"data.attributes.startDate","total":"data.attributes.episodeCount","art":"data.attributes.posterImage.medium","synopsis":"data.attributes.synopsis","subtype":"data.attributes.subtype","relations":{"path":"data","kind":"attributes.role","includeRef":"relationships.destination.data","id":"id","title":"attributes.canonicalTitle","art":"attributes.posterImage.medium","year":"attributes.startDate","typeToken":"type"},"links":[{"label":"Kitsu","path":"data.attributes.slug","template":"https://kitsu.app/anime/{id}"}]}',NULL,NULL,'anime','/anime/{id}/media-relationships?include=destination&page[limit]=20');
INSERT INTO "media_type_providers" VALUES('manga','kitsu','/manga','{"externalId":"id","title":"attributes.canonicalTitle","year":"attributes.startDate","total":"attributes.chapterCount","art":"attributes.posterImage.medium","synopsis":"attributes.synopsis","subtype":"attributes.subtype"}',NULL,NULL,'/manga/{id}','{"externalId":"data.id","title":"data.attributes.canonicalTitle","year":"data.attributes.startDate","total":"data.attributes.chapterCount","art":"data.attributes.posterImage.medium","synopsis":"data.attributes.synopsis","subtype":"data.attributes.subtype","relations":{"path":"data","kind":"attributes.role","includeRef":"relationships.destination.data","id":"id","title":"attributes.canonicalTitle","art":"attributes.posterImage.medium","year":"attributes.startDate","typeToken":"type"},"links":[{"label":"Kitsu","path":"data.attributes.slug","template":"https://kitsu.app/manga/{id}"}]}',NULL,NULL,'manga','/manga/{id}/media-relationships?include=destination&page[limit]=20');
INSERT INTO "media_type_providers" VALUES('anime','anilist',NULL,'{"externalId":"id","title":"title.romaji","year":"startDate.year","total":"episodes","art":"coverImage.large","synopsis":"description","subtype":"format","subtypeAcronyms":["tv","ova","ona"]}',NULL,NULL,NULL,'{"externalId":"data.Media.id","title":"data.Media.title.romaji","year":"data.Media.startDate.year","total":"data.Media.episodes","art":"data.Media.coverImage.large","synopsis":"data.Media.description","subtype":"data.Media.format","subtypeAcronyms":["tv","ova","ona"],"relations":{"path":"data.Media.relations.edges","kind":"relationType","id":"node.id","title":"node.title.romaji","art":"node.coverImage.large","year":"node.startDate.year","typeToken":"node.type"},"recommendations":{"path":"data.Media.recommendations.edges","id":"node.mediaRecommendation.id","title":"node.mediaRecommendation.title.romaji","art":"node.mediaRecommendation.coverImage.large","year":"node.mediaRecommendation.startDate.year","typeToken":"node.mediaRecommendation.type"},"links":[{"label":"AniList","path":"data.Media.siteUrl"}]}','{"kind":"json","value":{"query":"query ($search: String, $type: MediaType) { Page(page: 1, perPage: 20) { media(search: $search, type: $type, sort: SEARCH_MATCH) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format } } }","variables":{"search":"{term}","type":"ANIME"}}}','{"kind":"json","value":{"query":"query ($id: Int, $type: MediaType) { Media(id: $id, type: $type) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format siteUrl relations { edges { relationType node { id type title { romaji } coverImage { large } startDate { year } } } } recommendations(sort: RATING_DESC, perPage: 10) { edges { node { mediaRecommendation { id type title { romaji } coverImage { large } startDate { year } } } } } } }","variables":{"id":"{id}","type":"ANIME"}}}','ANIME',NULL);
INSERT INTO "media_type_providers" VALUES('manga','anilist',NULL,'{"externalId":"id","title":"title.romaji","year":"startDate.year","total":"chapters","art":"coverImage.large","synopsis":"description","subtype":"format"}',NULL,NULL,NULL,'{"externalId":"data.Media.id","title":"data.Media.title.romaji","year":"data.Media.startDate.year","total":"data.Media.chapters","art":"data.Media.coverImage.large","synopsis":"data.Media.description","subtype":"data.Media.format","relations":{"path":"data.Media.relations.edges","kind":"relationType","id":"node.id","title":"node.title.romaji","art":"node.coverImage.large","year":"node.startDate.year","typeToken":"node.type"},"recommendations":{"path":"data.Media.recommendations.edges","id":"node.mediaRecommendation.id","title":"node.mediaRecommendation.title.romaji","art":"node.mediaRecommendation.coverImage.large","year":"node.mediaRecommendation.startDate.year","typeToken":"node.mediaRecommendation.type"},"links":[{"label":"AniList","path":"data.Media.siteUrl"}]}','{"kind":"json","value":{"query":"query ($search: String, $type: MediaType) { Page(page: 1, perPage: 20) { media(search: $search, type: $type, sort: SEARCH_MATCH) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format } } }","variables":{"search":"{term}","type":"MANGA"}}}','{"kind":"json","value":{"query":"query ($id: Int, $type: MediaType) { Media(id: $id, type: $type) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format siteUrl relations { edges { relationType node { id type title { romaji } coverImage { large } startDate { year } } } } recommendations(sort: RATING_DESC, perPage: 10) { edges { node { mediaRecommendation { id type title { romaji } coverImage { large } startDate { year } } } } } } }","variables":{"id":"{id}","type":"MANGA"}}}','MANGA',NULL);
INSERT INTO "media_type_providers" VALUES('game','igdb',NULL,NULL,NULL,NULL,NULL,'{"externalId":"0.id","title":"0.name","subtype":"0.game_type.type","year":"0.first_release_date","yearFormat":"unix-seconds","art":"0.cover.image_id","synopsis":"0.summary","relations":{"path":"0.parent_game","kindConst":"parent","id":"id","title":"name","art":"cover.image_id","year":"first_release_date","yearFormat":"unix-seconds"},"recommendations":{"path":"0.similar_games","id":"id","title":"name","art":"cover.image_id","year":"first_release_date","yearFormat":"unix-seconds"},"links":[{"label":"IGDB","path":"0.url"}]}',NULL,NULL,NULL,NULL);
INSERT INTO "media_type_providers" VALUES('anime','mal','/anime','{"externalId":"node.id","title":"node.title","year":"node.start_date","total":"node.num_episodes","art":"node.main_picture.large","synopsis":"node.synopsis","score":"node.mean","subtype":"node.media_type","subtypeAcronyms":["tv","ova","ona"]}',NULL,NULL,'/anime/{id}','{"externalId":"id","title":"title","year":"start_date","total":"num_episodes","art":"main_picture.large","synopsis":"synopsis","score":"mean","subtype":"media_type","subtypeAcronyms":["tv","ova","ona"],"relations":{"path":"related_anime","id":"node.id","title":"node.title","art":"node.main_picture.large","kind":"relation_type_formatted","year":"node.start_date"},"recommendations":{"path":"recommendations","id":"node.id","title":"node.title","art":"node.main_picture.large","year":"node.start_date"}}',NULL,NULL,'anime',NULL);
INSERT INTO "media_type_providers" VALUES('manga','mal','/manga','{"externalId":"node.id","title":"node.title","year":"node.start_date","total":"node.num_chapters","art":"node.main_picture.large","synopsis":"node.synopsis","score":"node.mean","subtype":"node.media_type"}',NULL,NULL,'/manga/{id}','{"externalId":"id","title":"title","year":"start_date","total":"num_chapters","art":"main_picture.large","synopsis":"synopsis","score":"mean","subtype":"media_type","relations":{"path":"related_manga","id":"node.id","title":"node.title","art":"node.main_picture.large","kind":"relation_type_formatted","year":"node.start_date"},"recommendations":{"path":"recommendations","id":"node.id","title":"node.title","art":"node.main_picture.large","year":"node.start_date"}}',NULL,NULL,'manga',NULL);
INSERT INTO "media_type_providers" VALUES('podcast','kitsu','/anime','{"externalId":"id","title":"attributes.canonicalTitle","year":"attributes.startDate","total":"attributes.episodeCount","art":"attributes.posterImage.medium","synopsis":"attributes.synopsis","subtype":"attributes.subtype"}','/anime/{id}/episodes?page[limit]=20','{"number":"attributes.number","title":"attributes.canonicalTitle","synopsis":"attributes.synopsis","art":"attributes.thumbnail.original","date":"attributes.airdate","runtime":"attributes.length"}','/anime/{id}','{"externalId":"data.id","title":"data.attributes.canonicalTitle","year":"data.attributes.startDate","total":"data.attributes.episodeCount","art":"data.attributes.posterImage.medium","synopsis":"data.attributes.synopsis","subtype":"data.attributes.subtype","relations":{"path":"data","kind":"attributes.role","includeRef":"relationships.destination.data","id":"id","title":"attributes.canonicalTitle","art":"attributes.posterImage.medium","year":"attributes.startDate","typeToken":"type"},"links":[{"label":"Kitsu","path":"data.attributes.slug","template":"https://kitsu.app/anime/{id}"}]}',NULL,NULL,'anime','/anime/{id}/media-relationships?include=destination&page[limit]=20');
INSERT INTO "providers" VALUES(1,'tmdb','TMDB','https://api.themoviedb.org/3','This product uses the TMDB API but is not endorsed or certified by TMDB.','{"style":"query-key","param":"api_key","credential":"api_key"}','{"search":{"path":"/search/multi","queryParam":"query","query":{"include_adult":"{option:nsfw}","language":"{option:language}"}},"detail":{"path":"/movie/{id}","query":{"language":"{option:language}","append_to_response":"external_ids,recommendations"}},"test":{"path":"/configuration"}}','{"externalId":"id","title":"title","year":"release_date","art":"poster_path","synopsis":"overview"}','[{"key":"api_key","label":"API key","help":"Free, from your TMDB account settings under API."}]','[{"key":"nsfw","type":"boolean","label":"Include adult titles","default":false},{"key":"language","type":"string","label":"Metadata language","default":"en-US"}]','{"api_key":"chave-inventada"}','{"nsfw":true}',1798246731,1798246731,'https://image.tmdb.org/t/p/w342{path}',NULL,10000);
INSERT INTO "providers" VALUES(2,'openlibrary','Open Library','https://openlibrary.org',NULL,'{"style":"none"}','{"search":{"path":"/search.json","queryParam":"q","query":{"limit":"20","fields":"key,title,first_publish_year,cover_i,author_name"},"resultsPath":"docs"},"detail":{"path":"{id}.json"},"test":{"path":"/search.json","query":{"q":"test","limit":"1"}}}','{"externalId":"key","title":"title","year":"first_publish_year","art":"cover_i"}','[]','[]','{}','{}',1798246731,1798246731,'https://covers.openlibrary.org/b/id/{path}-M.jpg',NULL,10000);
INSERT INTO "providers" VALUES(3,'jikan','Jikan','https://api.jikan.moe/v4','Data from MyAnimeList, via the Jikan API.','{"style":"none"}','{"search":{"path":"/anime","queryParam":"q","query":{"limit":"20","sfw":"true"},"resultsPath":"data"},"detail":{"path":"/anime/{id}"},"test":{"path":"/anime","query":{"q":"test","limit":"1"}}}','{"externalId":"mal_id","title":"title","year":"year","total":"episodes","art":"images.jpg.image_url","synopsis":"synopsis","subtype":"type","score":"score","votes":"scored_by"}','[]','[]','{}','{}',1798246731,1798246731,NULL,'{"perSecond":1,"burst":3}',10000);
INSERT INTO "providers" VALUES(4,'kitsu','Kitsu','https://kitsu.app/api/edge',NULL,'{"style":"none"}','{"search":{"path":"/anime","queryParam":"filter[text]","query":{"page[limit]":"20"},"resultsPath":"data"},"detail":{"path":"/anime/{id}"},"test":{"path":"/anime","query":{"page[limit]":"1"}},"accept":"application/vnd.api+json"}','{"externalId":"id","title":"attributes.canonicalTitle","year":"attributes.startDate","art":"attributes.posterImage.medium","synopsis":"attributes.synopsis","subtype":"attributes.subtype"}','[]','[]','{}','{}',1798246731,1798246731,NULL,'{"perSecond":3,"burst":5}',30000);
INSERT INTO "providers" VALUES(5,'anilist','AniList','https://graphql.anilist.co',NULL,'{"style":"none"}','{"search":{"path":"/","queryParam":"","resultsPath":"data.Page.media","body":{"kind":"json","value":{"query":"query ($search: String, $type: MediaType) { Page(page: 1, perPage: 20) { media(search: $search, type: $type, sort: SEARCH_MATCH) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format } } }","variables":{"search":"{term}","type":"ANIME"}}}},"detail":{"path":"/","body":{"kind":"json","value":{"query":"query ($id: Int, $type: MediaType) { Media(id: $id, type: $type) { id title { romaji english } startDate { year } coverImage { large } description(asHtml: false) episodes chapters format siteUrl relations { edges { relationType node { id type title { romaji } coverImage { large } startDate { year } } } } recommendations(sort: RATING_DESC, perPage: 10) { edges { node { mediaRecommendation { id type title { romaji } coverImage { large } startDate { year } } } } } } }","variables":{"id":"{id}","type":"ANIME"}}}},"test":{"path":"/","body":{"kind":"json","value":{"query":"query { Page(perPage: 1) { media(id: 1) { id } } }"}}},"textFormat":"html"}','{"externalId":"id","title":"title.romaji","year":"startDate.year","art":"coverImage.large","synopsis":"description","subtype":"format"}','[]','[]','{}','{}',1798246731,1798246731,NULL,'{"perSecond":0.5,"burst":5}',10000);
INSERT INTO "providers" VALUES(6,'igdb','IGDB','https://api.igdb.com/v4',NULL,'{"style":"oauth-client-credentials","tokenUrl":"https://id.twitch.tv/oauth2/token","header":"Authorization","prefix":"Bearer ","idHeader":"Client-ID","credentials":{"id":"client_id","secret":"client_secret"}}','{"search":{"path":"/games","queryParam":"","body":{"kind":"apicalypse","template":"search \"{term}\"; fields name,cover.image_id,first_release_date,summary,total_rating,total_rating_count,url,game_type.type; limit 20;"}},"detail":{"path":"/games","body":{"kind":"apicalypse","template":"fields name,cover.image_id,first_release_date,summary,total_rating,total_rating_count,url,game_type.type,parent_game.name,parent_game.cover.image_id,parent_game.first_release_date,similar_games.name,similar_games.cover.image_id,similar_games.first_release_date; where id = {id};"}},"test":{"path":"/games","body":{"kind":"apicalypse","template":"fields id; limit 1;"}}}','{"externalId":"id","title":"name","subtype":"game_type.type","year":"first_release_date","yearFormat":"unix-seconds","art":"cover.image_id","synopsis":"summary"}','[{"key":"client_id","label":"Client ID","help":"Create an application at dev.twitch.tv/console/apps. Requires 2FA on the Twitch account."},{"key":"client_secret","label":"Client secret","help":"Shown once, when you generate it. Generating a new one invalidates the old."}]','[]','{}','{}',1798246731,1798246731,'https://images.igdb.com/igdb/image/upload/t_cover_big/{path}.jpg','{"perSecond":4,"burst":8}',10000);
INSERT INTO "providers" VALUES(7,'mal','MyAnimeList','https://api.myanimelist.net/v2','Data from MyAnimeList','{"style":"header-key","header":"X-MAL-Client-ID","credential":"client_id"}','{"search":{"path":"/anime","queryParam":"q","query":{"limit":"20","fields":"id,title,main_picture,start_date,synopsis,mean,media_type,num_episodes,num_chapters"},"resultsPath":"data"},"detail":{"path":"/anime/{id}","query":{"fields":"id,title,main_picture,start_date,synopsis,mean,media_type,num_episodes,num_chapters,related_anime{node{start_date}},related_manga{node{start_date}},recommendations{node{start_date}}"}},"test":{"path":"/anime","query":{"q":"test","limit":"1"}}}','{"externalId":"node.id","title":"node.title","year":"node.start_date","art":"node.main_picture.large","synopsis":"node.synopsis","score":"node.mean","subtype":"node.media_type"}','[{"key":"client_id","label":"Client ID","help":"Free, from myanimelist.net/apiconfig. Only the ID is needed."}]','[]','{}','{}',1798246731,1798246731,NULL,'{"perSecond":3,"burst":5}',10000);
INSERT INTO "provider_cache" VALUES('tmdb','/movie/1396','{}',1798246731,4102444800);
INSERT INTO "hidden_media_types" VALUES(1,'book');
INSERT INTO "notifications" VALUES(1,1,'user','info','import-finished','{"source":"csv","added":2,"problemCount":0}',NULL,1798246731,NULL,NULL);
INSERT INTO "notifications" VALUES(2,NULL,'instance','warning','provider-missing-key','{"provider":"IGDB","providerSlug":"igdb"}','instance:provider-missing-key:igdb',1798246731,NULL,NULL);
INSERT INTO "notifications" VALUES(3,NULL,'instance','warning','provider-missing-key','{"provider":"MyAnimeList","providerSlug":"mal"}','instance:provider-missing-key:mal',1798246731,NULL,NULL);
INSERT INTO "external_ids" VALUES(1,1,'tmdb','1396','tv',1798246731);
INSERT INTO "external_ids" VALUES(2,2,'tmdb','1396','movie',1798246731);
INSERT INTO "external_ids" VALUES(3,3,'anilist','21','anime',1798246731);
INSERT INTO "external_ids" VALUES(4,3,'mal','21','anime',1798246731);
INSERT INTO "external_ids" VALUES(5,7,'mal','21','manga',1798246731);
INSERT INTO "external_ids" VALUES(6,9,'tmdb','1396','tv',1798246731);
INSERT INTO "art_cache" VALUES(1,'tmdb','1396','tv','a1','image/jpeg',10,1798246731,1798246731);
INSERT INTO "art_cache" VALUES(2,'tmdb','1396','movie','b2','image/jpeg',20,1798246731,1798246731);
INSERT INTO "title_snapshots" VALUES(1,'tmdb','1396','tv','Faróis do Sul',2019,'Três faroleiros.',NULL,NULL,NULL,7.9,120,1798246731,1798246731);
INSERT INTO "title_snapshots" VALUES(2,'mal','21','manga','Casa de Sal',NULL,NULL,NULL,NULL,NULL,NULL,NULL,1798246731,1798246731);
INSERT INTO "preferred_search_sources" VALUES(1,'manga','mal');
INSERT INTO "import_jobs" VALUES(1,1,'import','csv','skip','done',NULL,2,2,2,0,0,1,0,'[]',NULL,'{}',1798246731,1798246731,NULL);
INSERT INTO "import_jobs" VALUES(2,1,'enrich','csv','skip','done',NULL,1,1,0,0,0,0,0,'[]',NULL,'{}',1798246731,1798246731,NULL);
INSERT INTO "sqlite_sequence" VALUES('media_types',7);
INSERT INTO "sqlite_sequence" VALUES('entries',9);
INSERT INTO "sqlite_sequence" VALUES('providers',7);
INSERT INTO "sqlite_sequence" VALUES('external_ids',6);
INSERT INTO "sqlite_sequence" VALUES('art_cache',2);
INSERT INTO "sqlite_sequence" VALUES('import_jobs',2);
INSERT INTO "sqlite_sequence" VALUES('users',2);
INSERT INTO "sqlite_sequence" VALUES('piles',2);
INSERT INTO "sqlite_sequence" VALUES('pile_entries',4);
INSERT INTO "sqlite_sequence" VALUES('event_log',4);
INSERT INTO "sqlite_sequence" VALUES('home_widgets',2);
INSERT INTO "sqlite_sequence" VALUES('widget_piles',1);
INSERT INTO "sqlite_sequence" VALUES('widget_entry_order',2);
INSERT INTO "sqlite_sequence" VALUES('notifications',3);
INSERT INTO "sqlite_sequence" VALUES('title_snapshots',2);
CREATE UNIQUE INDEX `pile_entries_pile_id_entry_id_unique` ON `pile_entries` (`pile_id`,`entry_id`);
CREATE UNIQUE INDEX `users_username_unique` ON `users` (`username`);
CREATE UNIQUE INDEX `widget_entry_order_widget_id_entry_id_unique` ON `widget_entry_order` (`widget_id`,`entry_id`);
CREATE UNIQUE INDEX `widget_piles_widget_id_pile_id_unique` ON `widget_piles` (`widget_id`,`pile_id`);
CREATE UNIQUE INDEX `media_types_slug_unique` ON `media_types` (`slug`);
CREATE UNIQUE INDEX `providers_slug_unique` ON `providers` (`slug`);
CREATE UNIQUE INDEX `notifications_dedupe_open` ON `notifications` (`dedupe_key`) WHERE "notifications"."dedupe_key" IS NOT NULL AND "notifications"."dismissed_at" IS NULL;
CREATE INDEX `notifications_user_created` ON `notifications` (`user_id`,`created_at`);
CREATE UNIQUE INDEX `external_ids_entry_id_provider_unique` ON `external_ids` (`entry_id`,`provider`);
CREATE UNIQUE INDEX `art_cache_provider_external_id_media_type_unique` ON `art_cache` (`provider`,`external_id`,`media_type`);
CREATE INDEX `art_cache_last_used_idx` ON `art_cache` (`last_used_at`);
CREATE INDEX `title_snapshots_fetched_at_idx` ON `title_snapshots` (`fetched_at`);
CREATE UNIQUE INDEX `title_snapshots_provider_external_id_media_type_unique` ON `title_snapshots` (`provider`,`external_id`,`media_type`);
CREATE UNIQUE INDEX `import_jobs_one_running` ON `import_jobs` (`status`,`kind`) WHERE `import_jobs`.`status` = 'running';
CREATE INDEX `import_jobs_user_started` ON `import_jobs` (`user_id`,`started_at`);
COMMIT;
