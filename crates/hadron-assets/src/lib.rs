//! `hadron-assets` : la ROM → des données prêtes à afficher (ADR-0008).
//!
//! Image : la ROM est un garde-manger, nos décodeurs (`hadron-formats`) savent ouvrir chaque
//! boîte, et cette crate prépare les ingrédients (sommets, images, mouvements des os). Le
//! client n'a plus qu'à les donner à la carte graphique.
//!
//! Rien de graphique ici : pas de fenêtre, pas de GPU. Tout se teste sans écran.
//! Aussi : les réglages de déplacement d'un Robo, calculés depuis ses fiches
//! ([`load_tuning`], EXP-017, relevé 19), pour `hadron-sim`.
//! Reprise de `robo-scene` (EXP-011), commune aux deux prototypes du comparatif (supprimés
//! le 2026-11-17 ; dernier commit qui les contient : `08ad5df`).

mod adventure;
mod ai;
mod arcade;
mod arcade_screen;
mod background;
mod brush;
mod brush_contest;
mod cinesco;
mod collision;
mod credits;
mod data_clear;
mod demo;
mod dive;
mod effects;
mod explo_map;
mod file;
mod free_battle;
mod fusion_prep;
mod garage;
mod hi;
mod hud;
mod item;
mod kiosk;
mod language;
mod launch;
mod loadout;
mod map_edges;
mod map_enter;
mod map_screen;
mod map_store;
mod map_table;
mod message_window;
mod mission;
pub mod mission_check;
mod movies;
mod names;
mod notes_screen;
mod portrait;
mod pose;
pub mod pose_screen;
pub mod ready_screen;
mod rewards;
mod robo;
mod saved;
mod script;
mod shop;
mod shop_art;
mod sound;
mod stage;
pub mod stairs_screen;
mod survive;
mod system_screen;
pub mod test_fire;
mod title_screen;
mod to_start;
pub mod tobe_screen;
mod training;
mod tuning;
mod venue;
mod vram;
pub mod world_map;

pub use adventure::{
    CHIBI_OAM, CHIBI_TILES_AT, ChibiArt, ChibiFrame, ChibiSheet, ChibiSprites, CommanderPanelArt,
    HERO_CHIBIS, MainMenuArt, MapPicture, chibi_path, load_chibi_art, load_chibi_tracks,
    load_commander_panel, load_dialog_anims, load_main_menu, load_map_grid, load_map_picture,
    menu_top, panel_bottom, top as map_top,
};
pub use ai::{commander_reward_class, load_ai_profile, load_commander_robo};
pub use arcade::{
    ARCADE_BEST_SCORES, ARCADE_COURSE_FLAGS, arcade_course_flags, arcade_flags, illegal_part_count,
    load_arcade_course, store_arcade_course,
};
pub use arcade_screen::{
    ArcadeArt, ArcadeSprites, Genre as ArcadeGenre, load_arcade_art, vram as arcade_vram,
};
pub use background::{
    BACKGROUND_CONTROL, BACKGROUND_MAP_AT, BACKGROUND_TILES_AT, END_FONT, END_LOWER,
    END_LOWER_SPRITES, EndLower, StageBackground, background_scroll, load_end_lower,
    load_stage_background,
};
pub use brush::{BrushBgArt, BrushObjArt, CLOTH_FRAME, load_brush_bg, load_brush_obj};
pub use brush_contest::{
    BRUSH_LAST_PICK, BrushLine, brush_levels, brush_pick, brush_result, brush_seconds,
    brush_seconds_from_frames, load_brush_list,
};
pub use cinesco::{CinescoArt, load_cinesco};
pub use collision::load_collision_world;
pub use credits::{
    CreditsArt, CreditsBg, CreditsLine, CreditsScript, END_PLACE as CREDITS_END_PLACE,
    load_credits_art, load_credits_script,
};
pub use data_clear::{DataClearArt, DataClearScreenArt, load_data_clear, vram as data_clear_vram};
pub use demo::{COMBO_FILMS, DEMO_COUNT, Demo, DemoLine, Replay};
pub use dive::{DIVE_ARCHIVE, DiveArt, dive_top, load_dive};
pub use effects::{
    CHARGE_MODEL, EFFECT_MODELS, WALL_HIT_MODEL, load_charge_lengths, load_effect_lengths,
};
pub use explo_map::{PARK_TOWN, explo_map_chibis, load_explo_map};
pub use file::{archive_member, plain_file, sheet_names};
pub use free_battle::{
    BOYC, BOYC_COMMANDER, BattleRules, DREAM_RULES, expand_script_message, game_var_at,
    load_battle_rules,
};
pub use fusion_prep::{FusionPrep, Request, fusion_prep};
pub use garage::{
    DIRT_RECORDS, DirtRoboArt, GARAGE_OBJ_ARCHIVE, GARAGE_TOP_ARCHIVE, GarageBottomArt,
    GarageBoxArt, GarageCusArt, GarageCusObjArt, GarageListTexts, GarageObjArt, GarageRenameArt,
    GarageTexts, GarageTopArt, PLACEHOLDERS, SpriteBank, diorama_files, diorama_music,
    diorama_names, dirt_robo, dirt_spot_tiers, expand_message_codes, garage_parts, garage_tiers,
    load_dirt_robo, load_garage_bottom, load_garage_box, load_garage_cus, load_garage_cus_obj,
    load_garage_list_texts, load_garage_obj, load_garage_rename, load_garage_texts,
    load_garage_top, load_text_icons, part_order_classes, pose_input, sprite_bank_in,
};
pub use garage::{
    GarageRenameObjArt, cloth_lines, default_loadout, demo_loadout, load_garage_rename_obj,
    polish_rules, polish_sheet, rename_tables, reset_dirt, rest_joints, save_dirt_rules,
    shape_triangles, spot_levels, store_cloths, store_decor, store_dirt_level, store_garage,
    store_polish, with_demo_loadout,
};
pub use hi::{
    DirtLevels, DirtTexture, body_motion_hi_names, dirt_archive_path, dirt_texture, dirt_variant,
    hi_body_model_path, hi_part_model_path,
};
pub use hud::{
    END_WORDS, EndWordSprites, HUD_BOTTOM, HUD_TOP, HudSprites, KEY_PANEL, KO_TILES_AT,
    KO_TILES_SIZE, KeyPanel, KoSprites, LOWER_MAPS_AT, LOWER_TILES_AT, LowerScreen, PAUSE_MAPS_AT,
    PAUSE_RESTORE_AT, PAUSE_TILES_AT, PauseArt, REAR_FRAME_AT, TOP_OBJ_VRAM_SIZE, copy_ko_tiles,
    load_end_word, load_hud_sprites, load_key_panel, load_ko_sprites, load_lower_screen,
    load_pause_art,
};
pub use item::{ItemAsset, OpenEffectAsset, load_item, load_item_sheet, load_open_effect};
pub use kiosk::{
    ArenaSelectArt, ArenaThumb, FreeSetupArt, KIOSK_MODE, KIOSK_RULES, KioskFight, arena_vram,
    kiosk_venue, load_arena_select, load_arena_select_art, load_free_setup_art, setup_vram,
    start_kiosk_fight,
};
pub use language::{NUMBER_PREFIX, use_europe_chibi, use_europe_language};
pub use launch::{TRAIL_MODEL, load_cannon_intro, load_launch, load_trail_frames};
pub use loadout::{Loadout, OUR_BODY, OUR_BOMB, OUR_GUN, OUR_LEGS, OUR_POD, UnknownSheet};
pub use map_edges::{EdgePlan, EdgeRule, Patch, SeenRows, Side, edge_rule, seen_rows, wide_span};
pub use map_enter::{
    CHIBI_MOSAIC, MapStart, approach, enter_map, map_chibis, map_music, new_game_map, pass_to_map,
    read_game, start_field, start_map,
};
pub use map_screen::{MapCellArt, MapTop, SeaArt, load_map_top, sea as map_sea};
pub use map_store::{
    add_play_time, restore_map_state, restore_script_state, resume_map, store_game_vars,
    store_map_state, stored_map,
};
pub use map_table::{MAP_COUNT, MapEntry, Warp, map_by_name, map_table, return_warp};
pub use message_window::{
    BgCellArt, CursorArt, MessageWindowArt, WINDOW_MESSAGES, load_message_window, window_top,
};
pub use mission::{
    Mission, allowed_parts, goal_text, mission, replace_forbidden_parts, store_mission_result,
    worn_parts,
};
pub use movies::{
    COMPANY_ARCHIVE, CompanyLogos, FilmFiles, LogoArt, MOVIE_OVERLAY_ARCHIVE, MovieOverlayArt,
    company_layout, load_company_logos, load_film, load_movie_overlay, load_vx_tables,
};
pub use names::{DisplayName, PARTS_NAME_FILE, display_names};
pub use notes_screen::{
    ADVICE_ARCHIVE, NotesBottomArt, NotesObjArt, NotesScreenArt, NotesTexts, load_advice_tables,
    load_notes_bottom, load_notes_obj, load_notes_texts, load_notes_top, place as notes_place,
};
pub use portrait::{PORTRAIT_PALETTE_BYTES, PortraitArt, load_portrait, portrait_data};
pub use pose::{
    CANNON_MODEL, INTRO_CAMERA_BONE, alt_attack_name, clip_from, load_alt_attack_clip,
    load_body_clips, load_body_rig, load_camera_path, load_cannon_rig, load_gun_muzzle,
    load_intro_path,
};
pub use pose_screen::{PoseBgArt, PoseObjArt, load_pose_bg, load_pose_obj};
pub use rewards::load_reward_tables;
pub use robo::{
    Blend, PartKind, RoboScene, SceneAnimation, ScenePart, SceneTexture, SceneVertex, Wrap,
    body_animations, body_model_path, body_motion_names, bomb_model_path, column_major,
    gun_model_path, leg_model_path, load_assembled_robo, load_robo, pod_model_path,
};
pub use saved::{
    ItemRow, PARTS_INFO_FILE, PlayRecord, SavedGame, StartDirt, add_battle_record,
    add_fusion_gauge, catalog_attr, catalog_line, catalog_rows, complete_save, demo_game,
    dirt_of_lines, fusion_gauge, genre_catalog, give_part, hero_sheet_args, item_owned, item_rows,
    notes_progress, owned_dirt, owned_flags_at, part_counts, part_display_name, part_flags,
    part_group, part_index, player_title_message, read_saved_game, set_fusion_gauge,
    set_name_class, starting_part, store_best_combo, store_dirt, store_system_values,
    subject_states, system_values,
};
pub use script::{
    all_scripts, game_day, game_vars, install_day_script, load_events, load_program, load_script,
    map_program, run_load_events, script_path, set_game_day, spawn_order, untranslated_commands,
};
pub use shop::{
    diorama_chances, item_shop_boxes, load_shop_sheet, parts_shop_shelves, store_deal, store_money,
};
pub use shop_art::{ItemShopArt, PartsShopArt, ShopCells, load_item_shop_art, load_parts_shop_art};
pub use sound::BattleSound;
pub use stage::{
    StageLayout, load_arena_motion, load_debris_length, load_stage, load_stage_lamps,
    load_waypoints, stage_names,
};
pub use survive::{SURVIVE_RECORD, SURVIVE_RULES, SurviveTables, store_survive_result};
pub use system_screen::{
    BattleDataBottomArt, InfoObjArt, ItemsBottomArt, ItemsTopArt, SYSTEM_ARCHIVE, SystemBottomArt,
    SystemObjArt, SystemObjDownArt, SystemTexts, SystemTopArt, ViewerObjArt, battle_bottom,
    battle_options, bottom as system_bottom, info_obj, items_bottom, items_top, key_configs,
    load_battle_data_bottom, load_battle_data_top, load_info_obj, load_items_bottom,
    load_items_top, load_system_bottom, load_system_obj, load_system_obj_down, load_system_texts,
    load_system_top, load_viewer_obj, place_back, top as system_top, top_cells as system_top_cells,
};
pub use title_screen::{
    MenuBackground, TITLE_MENU_BG_ARCHIVE, TITLE_MENU_OBJ_ARCHIVE, TITLE_PRESS_ARCHIVE,
    TITLE_TOP_ARCHIVE, TitleBottomArt, TitleObjArt, TitleTexts, TitleTopArt, load_title_bottom,
    load_title_obj, load_title_texts, load_title_top, title_bottom, title_sprites, title_top,
};
pub use to_start::{TO_START_PALETTE, TO_START_TILES_AT, ToStartArt, load_to_start};
pub use training::{
    ARENA_COLLISION, ARENA_MODEL, OUR_PARTS, OurParams, TARGET_BODY, TARGET_LEG_SHEET,
    TARGET_PARTS, body_sheet, gun_sheet, load_aim_height, load_body_poser, load_dirt_colors,
    load_duel, load_foe_params, load_fusion, load_gun_params_of, load_mover_params,
    load_mover_params_with_legs, load_our_params, load_poser, load_terrain,
};
pub use tuning::{
    CLEAN, COMMON_FILE, air_charge_params, body_stats, bomb_params, charge_params, common_tuning,
    dirt_rules, gun_params, load_air_charge_params, load_body_size, load_body_traits,
    load_bomb_attack, load_bomb_params, load_bubble, load_charge_params, load_defense,
    load_fusion_rules, load_gun_attack, load_gun_params, load_hit_radius, load_model_scale,
    load_pod_attack, load_pod_params, load_push_radius, load_react_params, load_soil_amounts,
    load_tuning, mode_factors, pod_params, read_sheet, robo_tuning,
};
pub use venue::{STREET_PITCH, Venue, VenueError, street_start_camera};
pub use vram::{
    PALETTE_MEMORY, SwappedTexture, TEXTURE_MEMORY, TextureBinding, VideoMemory, VramError,
};

use hadron_formats::FormatError;
use hadron_rom::{DecompressError, NarcError};

/// Ce qui peut empêcher de préparer un asset.
///
/// Chaque cas garde le **chemin** du fichier en cause, et, quand l'erreur vient d'une autre
/// crate, l'erreur d'origine (`#[source]`) : `anyhow` affiche alors toute la chaîne.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    /// Aucun fichier, ni aucune archive, ne correspond au chemin.
    #[error("{0} : fichier absent de la ROM")]
    MissingFile(String),

    /// L'archive existe, mais ne contient pas ce fichier.
    #[error("{inner} : absent de l'archive {archive}")]
    MissingInArchive { archive: String, inner: String },

    /// Le fichier commence par la signature LZ10, mais ne se décompresse pas.
    #[error("{path} : LZ10 illisible")]
    Lz10 {
        path: String,
        #[source]
        source: DecompressError,
    },

    /// Le début du chemin désigne un fichier qui n'est pas une archive NARC.
    #[error("{path} n'est pas une archive NARC")]
    Narc {
        path: String,
        #[source]
        source: NarcError,
    },

    /// Un de nos décodeurs a refusé le contenu du fichier.
    #[error("{path} : contenu illisible")]
    Format {
        path: String,
        #[source]
        source: FormatError,
    },

    /// La sauvegarde n'a pas de partie (cartouche neuve, ou abîmée).
    #[error("la sauvegarde n'a pas de partie")]
    NoSavedGame,

    /// Une pièce de la sauvegarde manque au catalogue des pièces du programme ARM9.
    #[error("{0} : absente du catalogue des pièces")]
    NotInCatalog(String),

    /// Une table du programme ARM9 n'a pas la ligne demandée.
    #[error("{0} : absente du programme ARM9")]
    NotInArm9(String),

    /// Le fichier se lit, mais ne contient aucun modèle.
    #[error("{0} : aucun modèle dans ce fichier")]
    NoModel(String),
    /// Une recette de corps que l’exécuteur du dessin ne sait pas jouer (EXP-038).
    #[error("{0} : reprise de case entre un os et un dessin (recette non gérée)")]
    UnsupportedRecipe(String),

    /// Un morceau d'une pièce n'a pas de place dans le corps : os du corps absent, ou morceau
    /// de jambes qui ne suit ni `msh_hizaL` ni `msh_hizaR` (aucun dans la ROM, H-035).
    #[error("{path} : l'os {bone} n'a pas de place dans le corps")]
    NoAttachment { path: String, bone: String },

    /// L'archive son (`music/sound_data.sdat`) ou le code de l'ARM9 ne donne pas ce que le son
    /// attend.
    #[error("son : {0}")]
    Audio(#[from] hadron_audio::AudioError),
}
