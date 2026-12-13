//! Bardwidth v0.16.0 | Launcher discovery and scan diagnostics without installed clients.

use super::*;
use crate::installed_games::DetectedGame;
use std::io::Write;

fn file(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn json(path: &Path, value: Value) {
    file(path, serde_json::to_vec(&value).unwrap());
}

fn program(path: &Path) {
    file(path, b"MZ\0\0installed game fixture");
}

fn jar(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut archive = zip::ZipWriter::new(fs::File::create(path).unwrap());
    archive
        .start_file(
            "net/minecraft/client/main/Main.class",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    archive.write_all(b"installed client fixture").unwrap();
    archive.finish().unwrap();
}

fn version(root: &Path, id: &str) {
    json(
        &root.join(format!("versions/{id}/{id}.json")),
        serde_json::json!({"id":id,"mainClass":"net.minecraft.client.main.Main"}),
    );
    jar(&root.join(format!("versions/{id}/{id}.jar")));
}

fn games(sources: Sources) -> Vec<DetectedGame> {
    let mut scanner = Scanner::default();
    scan(&sources, &mut scanner);
    scanner.games.into_values().collect()
}

fn install_roots(game: &DetectedGame) -> BTreeSet<PathBuf> {
    game.install_paths
        .iter()
        .map(|path| path.canonicalize().unwrap())
        .collect()
}

fn assert_install_root(game: &DetectedGame, expected: &Path) {
    let canonical = expected.canonicalize().unwrap();
    assert!(game.install_paths.contains(&canonical));
    assert!(
        game.install_paths
            .iter()
            .any(|path| comparable(path) == comparable(expected))
    );
    assert_eq!(install_roots(game), BTreeSet::from([canonical]));
}

#[test]
fn riot_metadata_finds_real_league_and_valorant_games_outside_default_folders() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("ProgramData/Riot Games");
    let league = temp.path().join("Another drive/League");
    let valorant = temp.path().join("Another drive/Valorant/live");
    program(&league.join("Game/League of Legends.exe"));
    program(&league.join("LeagueClient.exe"));
    program(&valorant.join("VALORANT.exe"));
    program(&valorant.join("ShooterGame/Binaries/Win64/VALORANT-Win64-Shipping.exe"));
    file(
        &data.join("Metadata/league_of_legends.live/league_of_legends.live.product_settings.yaml"),
        format!(
            "product_install_full_path: {}\n",
            serde_json::to_string(&league).unwrap()
        ),
    );
    json(
        &data.join("RiotClientInstalls.json"),
        serde_json::json!({"associated_client":{
            valorant.join("VALORANT.exe").to_string_lossy().to_string(): "unused client path"
        }}),
    );
    let found = games(Sources {
        riot: vec![data],
        ..Default::default()
    });
    assert_eq!(found.len(), 2);
    let league_found = found
        .iter()
        .find(|game| game.id == "riot:league_of_legends")
        .unwrap();
    assert_eq!(league_found.executables, ["league of legends.exe"]);
    assert_install_root(league_found, &league);
    assert_eq!(
        found
            .iter()
            .find(|game| game.id == "riot:valorant")
            .unwrap()
            .executables,
        ["valorant-win64-shipping.exe"]
    );
}

#[test]
fn riot_launcher_only_and_unfinished_installs_are_not_games() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Riot Games");
    program(&root.join("Riot Client/RiotClientServices.exe"));
    program(&root.join("League of Legends/LeagueClient.exe"));
    program(&root.join("VALORANT/live/VALORANT.exe"));
    assert!(
        games(Sources {
            riot_roots: vec![root],
            ..Default::default()
        })
        .is_empty()
    );
}

#[test]
fn minecraft_java_instances_keep_stable_separate_paths_with_a_shared_runtime() {
    let temp = tempfile::tempdir().unwrap();
    let vanilla = temp.path().join(".minecraft");
    let pack = temp.path().join("Instances/Engineering pack");
    fs::create_dir_all(&pack).unwrap();
    version(&vanilla, "1.21.1");
    let java =
        vanilla.join("runtime/java-runtime-gamma/windows-x64/java-runtime-gamma/bin/javaw.exe");
    program(&java);
    json(
        &vanilla.join("launcher_profiles.json"),
        serde_json::json!({"profiles":{
            "vanilla":{"name":"Latest release","lastVersionId":"1.21.1"},
            "pack":{"name":"Engineering pack","gameDir":pack,"lastVersionId":"1.21.1","javaDir":java}
        }}),
    );
    let found = games(Sources {
        minecraft: vec![vanilla.clone()],
        ..Default::default()
    });
    let repeated = games(Sources {
        minecraft: vec![vanilla.clone()],
        ..Default::default()
    });
    assert_eq!(found, repeated);
    assert_eq!(found.len(), 2);
    assert_ne!(found[0].id, found[1].id);
    for game in &found {
        assert_eq!(game.executables, ["javaw.exe"]);
        let roots = install_roots(game);
        assert_eq!(roots.len(), 1);
        assert!(!roots.contains(&java.parent().unwrap().canonicalize().unwrap()));
    }
    assert_eq!(
        found
            .iter()
            .flat_map(install_roots)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            vanilla.canonicalize().unwrap(),
            pack.canonicalize().unwrap()
        ])
    );
    for expected in [&vanilla, &pack] {
        let canonical = expected.canonicalize().unwrap();
        let game = found
            .iter()
            .find(|game| install_roots(game).contains(&canonical))
            .unwrap();
        assert_install_root(game, expected);
    }
    assert!(is_shared_runtime("JavaW.exe"));
    assert!(!is_shared_runtime("minecraft.windows.exe"));
}

#[test]
fn minecraft_requires_a_downloaded_client_and_a_real_runtime() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(".minecraft");
    json(
        &root.join("versions/1.21.1/1.21.1.json"),
        serde_json::json!({"id":"1.21.1"}),
    );
    file(
        &root.join("versions/1.21.1/1.21.1.jar"),
        b"PK\x03\x04unfinished download",
    );
    program(&root.join("runtime/bin/javaw.exe"));
    assert!(
        games(Sources {
            minecraft: vec![root.clone()],
            ..Default::default()
        })
        .is_empty()
    );
    version(&root, "1.21.1");
    fs::remove_file(root.join("runtime/bin/javaw.exe")).unwrap();
    assert!(
        games(Sources {
            minecraft: vec![root],
            ..Default::default()
        })
        .is_empty()
    );
}

#[test]
fn minecraft_bedrock_and_preview_are_found_without_adding_the_store_launcher() {
    let temp = tempfile::tempdir().unwrap();
    let apps = temp.path().join("WindowsApps");
    program(&apps.join("Microsoft.MinecraftUWP_1.0_x64__8wekyb3d8bbwe/Minecraft.Windows.exe"));
    program(
        &apps.join("Microsoft.MinecraftWindowsBeta_1.0_x64__8wekyb3d8bbwe/Minecraft.Windows.exe"),
    );
    program(&apps.join("Microsoft.4297127D64EC6_1.0_x64__8wekyb3d8bbwe/MinecraftLauncher.exe"));
    file(
        &apps.join("Microsoft.MinecraftUWP_2.0_x64__8wekyb3d8bbwe/AppxManifest.xml"),
        "not installed",
    );
    let found = games(Sources {
        bedrock: vec![apps],
        ..Default::default()
    });
    assert_eq!(
        found
            .iter()
            .map(|game| game.id.as_str())
            .collect::<Vec<_>>(),
        ["minecraft:bedrock", "minecraft:bedrock-preview"]
    );
    assert!(
        found
            .iter()
            .all(|game| game.executables == ["minecraft.windows.exe"])
    );
}

#[test]
fn curseforge_uses_configured_roots_and_skips_downloading_instances() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Custom modding folder");
    let config = temp.path().join("CurseForge/settings.json");
    json(
        &config,
        serde_json::json!({"minecraft":{"minecraftRootPath":root}}),
    );
    version(&root.join("Install"), "1.20.1");
    program(&root.join("Install/runtime/jre/bin/javaw.exe"));
    json(
        &root.join("Instances/Complete pack/minecraftinstance.json"),
        serde_json::json!({"name":"Complete pack","gameVersion":"1.20.1","isInstalled":true}),
    );
    json(
        &root.join("Instances/Pending pack/minecraftinstance.json"),
        serde_json::json!({"name":"Pending pack","gameVersion":"1.20.1","isInstalling":true}),
    );
    let found = games(Sources {
        curseforge_config: vec![config],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Minecraft: Complete pack (CurseForge)");
    assert_install_root(&found[0], &root.join("Instances/Complete pack"));
}

#[test]
fn prism_reads_custom_instance_directory_and_the_shared_downloaded_client() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("PrismLauncher");
    let instances = temp.path().join("Portable Instances");
    let instance = instances.join("RND Pack");
    fs::create_dir_all(instance.join(".minecraft")).unwrap();
    file(
        &root.join("prismlauncher.cfg"),
        format!("InstanceDir={}\n", instances.to_string_lossy()),
    );
    file(
        &instance.join("instance.cfg"),
        "name=RND Pack\nInstanceType=OneSix\n",
    );
    json(
        &instance.join("mmc-pack.json"),
        serde_json::json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}),
    );
    jar(&root.join("libraries/com/mojang/minecraft/1.21.1/minecraft-1.21.1-client.jar"));
    program(&root.join("java/java-runtime/bin/javaw.exe"));
    let found = games(Sources {
        prism: vec![root],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Minecraft: RND Pack (Prism)");
    assert_install_root(&found[0], &instance.join(".minecraft"));
}

fn protobuf(field: u8, value: &[u8]) -> Vec<u8> {
    let mut result = vec![(field << 3) | 2];
    let mut length = value.len();
    while length >= 128 {
        result.push((length as u8 & 127) | 128);
        length >>= 7;
    }
    result.push(length as u8);
    result.extend(value);
    result
}

#[test]
fn battle_net_reads_product_database_and_active_builds_with_real_game_programs() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Libraries");
    let wow = root.join("World of Warcraft");
    program(&wow.join("_retail_/Wow.exe"));
    file(
        &wow.join(".build.info"),
        "Active!DEC:1|Product!STRING:0\n1|wow\n",
    );
    let diablo = temp.path().join("Other library/Diablo III");
    program(&diablo.join("x64/Diablo III64.exe"));
    let mut product = protobuf(1, b"diablo3");
    product.extend(protobuf(2, b"D3"));
    product.extend(protobuf(
        3,
        &protobuf(1, diablo.to_string_lossy().as_bytes()),
    ));
    let db = temp.path().join("Battle.net/Agent/product.db");
    file(&db, protobuf(1, &product));
    let pending = root.join("Pending Overwatch");
    program(&pending.join("_retail_/Overwatch.exe"));
    file(
        &pending.join(".build.info"),
        "Active!DEC:1|Product!STRING:0\n0|pro\n",
    );
    let found = games(Sources {
        battle_net: vec![db],
        battle_roots: vec![root],
        ..Default::default()
    });
    assert_eq!(
        found
            .iter()
            .map(|game| game.id.as_str())
            .collect::<Vec<_>>(),
        ["battlenet:diablo3", "battlenet:wow"]
    );
    assert_eq!(found[0].executables, ["diablo iii64.exe"]);
    assert!(protobuf_fields(&[0x0a, 0xff, 0xff, 0xff]).is_none());
}

#[test]
fn epic_configured_metadata_recovers_a_moved_library_and_rejects_engine_software() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("Custom Epic Data");
    let game = temp.path().join("Moved Library/Adventure");
    program(&game.join("Adventure.exe"));
    json(
        &data.join("Manifests/adventure.item"),
        serde_json::json!({"AppName":"adventure","DisplayName":"Adventure","InstallLocation":temp.path().join("missing"),"LaunchExecutable":"Adventure.exe"}),
    );
    let list = temp.path().join("LauncherInstalled.dat");
    json(
        &list,
        serde_json::json!({"InstallationList":[{"AppName":"adventure","InstallLocation":game}]}),
    );
    let editor = temp.path().join("Unreal Engine");
    program(&editor.join("UnrealEditor.exe"));
    json(
        &data.join("Manifests/engine.item"),
        serde_json::json!({"AppName":"UE_5.5","DisplayName":"Unreal Engine","InstallLocation":editor}),
    );
    let found = games(Sources {
        epic_data: vec![data],
        epic_lists: vec![list],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "epic:adventure");
    assert_install_root(&found[0], &game);
}

#[test]
fn modrinth_current_database_uses_custom_storage_and_skips_partial_instances() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("ModrinthApp");
    let data = temp.path().join("Custom Modrinth Data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(data.join("profiles/Working pack")).unwrap();
    fs::create_dir_all(data.join("profiles/Downloading pack")).unwrap();
    jar(&data.join("meta/versions/1.21.1/1.21.1.jar"));
    let java = data.join("meta/java_versions/java21/bin/javaw.exe");
    program(&java);
    let database = Connection::open(root.join("app.db")).unwrap();
    database.execute_batch("CREATE TABLE settings (id INTEGER, custom_dir TEXT); CREATE TABLE java_versions (path TEXT); CREATE TABLE instances (id TEXT, path TEXT, name TEXT, install_stage TEXT, applied_content_set_id TEXT); CREATE TABLE instance_content_sets (id TEXT, game_version TEXT);").unwrap();
    database
        .execute(
            "INSERT INTO settings VALUES (0, ?1)",
            [data.to_string_lossy().as_ref()],
        )
        .unwrap();
    database
        .execute(
            "INSERT INTO java_versions VALUES (?1)",
            [java.to_string_lossy().as_ref()],
        )
        .unwrap();
    database.execute_batch("INSERT INTO instance_content_sets VALUES ('content', '1.21.1'); INSERT INTO instances VALUES ('one','Working pack','Working pack','installed','content'); INSERT INTO instances VALUES ('two','Downloading pack','Downloading pack','installing','content');").unwrap();
    drop(database);
    let before = fs::read(root.join("app.db")).unwrap();
    let found = games(Sources {
        modrinth: vec![root.clone()],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Minecraft: Working pack (Modrinth)");
    assert_eq!(fs::read(root.join("app.db")).unwrap(), before);
    let read_only = readonly_database(&root.join("app.db")).unwrap();
    assert!(read_only.execute("DELETE FROM instances", []).is_err());
}

#[test]
fn amazon_database_only_adds_completed_native_games() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("GameInstallInfo.sqlite");
    let game = temp.path().join("Amazon Games/Adventure");
    program(&game.join("Adventure.exe"));
    let database = Connection::open(&db).unwrap();
    database.execute_batch("CREATE TABLE DbSet (Id TEXT, ProductTitle TEXT, InstallDirectory TEXT, Installed INTEGER);").unwrap();
    database
        .execute(
            "INSERT INTO DbSet VALUES ('complete','Adventure',?1,1)",
            [game.to_string_lossy().as_ref()],
        )
        .unwrap();
    database
        .execute(
            "INSERT INTO DbSet VALUES ('partial','Pending',?1,0)",
            [game.to_string_lossy().as_ref()],
        )
        .unwrap();
    drop(database);
    let found = games(Sources {
        amazon: vec![db],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "amazon:complete");
}

#[test]
fn itch_uses_registered_install_locations_and_leaves_tools_out() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("itch");
    fs::create_dir_all(root.join("db")).unwrap();
    let library = temp.path().join("Custom itch library");
    program(&library.join("Adventure/adventure.exe"));
    program(&library.join("Editor/editor-app.exe"));
    let database = Connection::open(root.join("db/butler.db")).unwrap();
    database.execute_batch("CREATE TABLE caves (game_id INTEGER, custom_install_folder TEXT, install_location_id TEXT, install_folder_name TEXT, installed_at TEXT, morphing INTEGER); CREATE TABLE games (id INTEGER, title TEXT, classification TEXT); CREATE TABLE install_locations (id TEXT, path TEXT); INSERT INTO games VALUES (1,'Adventure','game'); INSERT INTO games VALUES (2,'Editor','tool'); INSERT INTO caves VALUES (1,'','library','Adventure','2026-01-01',0); INSERT INTO caves VALUES (2,'','library','Editor','2026-01-01',0);").unwrap();
    database
        .execute(
            "INSERT INTO install_locations VALUES ('library',?1)",
            [library.to_string_lossy().as_ref()],
        )
        .unwrap();
    drop(database);
    let found = games(Sources {
        itch: vec![root],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "itch:1");
}

#[test]
fn registered_launcher_entries_keep_games_and_reject_clients_and_unknown_software() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Game");
    program(&path.join("game.exe"));
    let ea = registered_game(
        "EA-GAME-ID",
        "A Game",
        "electronic arts",
        "uninstall.exe",
        &path,
    )
    .unwrap();
    let rockstar = registered_game(
        "key",
        "Red Dead Redemption 2",
        "rockstar games",
        "Launcher.exe -uninstall=rdr2",
        &path,
    )
    .unwrap();
    assert_eq!((ea.source, ea.id.as_str()), ("ea", "EA-GAME-ID"));
    assert_eq!(
        (rockstar.source, rockstar.id.as_str()),
        ("rockstar", "rdr2")
    );
    assert!(
        registered_game(
            "client",
            "EA app",
            "electronic arts",
            "uninstall.exe",
            &path
        )
        .is_none()
    );
    assert!(
        registered_game(
            "editor",
            "An editor",
            "other vendor",
            "uninstall.exe",
            &path
        )
        .is_none()
    );
    let found = games(Sources {
        registered: vec![
            ea,
            rockstar,
            RegisteredGame {
                source: "ubisoft",
                id: "123".into(),
                name: "A Ubisoft Game".into(),
                path,
            },
        ],
        ..Default::default()
    });
    assert_eq!(found.len(), 3);
}

#[test]
fn a_bad_optional_database_does_not_block_other_launcher_results() {
    let temp = tempfile::tempdir().unwrap();
    let league = temp.path().join("Riot Games/League of Legends");
    program(&league.join("Game/League of Legends.exe"));
    let db = temp.path().join("broken.sqlite");
    file(&db, "not a database");
    let found = games(Sources {
        riot_roots: vec![league],
        amazon: vec![db],
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "riot:league_of_legends");
}

#[test]
fn partial_launcher_failures_are_reported_alongside_successful_games() {
    let temp = tempfile::tempdir().unwrap();
    let league = temp.path().join("Riot Games/League of Legends");
    program(&league.join("Game/League of Legends.exe"));
    let db = temp.path().join("broken.sqlite");
    file(&db, "not a database");
    let absent = temp.path().join("Drive currently offline");
    let mut scanner = Scanner::default();
    scan(
        &Sources {
            riot_roots: vec![league],
            amazon: vec![db],
            itch: vec![absent],
            ..Default::default()
        },
        &mut scanner,
    );
    assert_eq!(scanner.games.len(), 1);
    let riot = &scanner.reports["riot"].report;
    assert_eq!(riot.games_found, 1);
    assert_eq!(riot.status(), "Scan complete");
    let amazon = &scanner.reports["amazon"].report;
    assert!(amazon.unrecognized_records > 0);
    assert!(amazon.needs_attention());
    let itch = &scanner.reports["itch"].report;
    assert_eq!(itch.locations_checked, 1);
    assert_eq!(itch.locations_present, 0);
    assert_eq!(itch.unreadable_records, 0);
    assert_eq!(itch.status(), "No launcher library found");
}

#[test]
fn incompatible_manifest_and_bounded_database_are_distinct_scan_failures() {
    let temp = tempfile::tempdir().unwrap();
    let riot = temp.path().join("Riot metadata");
    json(
        &riot.join("RiotClientInstalls.json"),
        serde_json::json!({"future_schema": []}),
    );
    let amazon = temp.path().join("large.sqlite");
    fs::File::create(&amazon)
        .unwrap()
        .set_len(MAX_DATABASE_BYTES + 1)
        .unwrap();
    let mut scanner = Scanner::default();
    scan(
        &Sources {
            riot: vec![riot],
            amazon: vec![amazon],
            ..Default::default()
        },
        &mut scanner,
    );
    assert_eq!(scanner.reports["riot"].report.unrecognized_records, 1);
    assert!(scanner.reports["amazon"].report.scan_limited);
    assert_eq!(scanner.reports["amazon"].report.unrecognized_records, 0);
}
