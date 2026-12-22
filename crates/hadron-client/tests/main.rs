//! Le programme de tests d'intégration du client (intermède « ménage et optimisation »,
//! palier 1). Chaque fichier de `tests/` y devient un module : un programme à compiler et à
//! lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en parallèle. Seuls
//! `bench.rs` et `capture.rs`, qui ouvrent la carte graphique, ont leur programme : `gpu.rs`.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-client --test tests software_frames::`.

// Les fils des tests se disputaient le verrou unique du tas de Windows (57 fils sur 65 en
// attente, intermède, palier 3) : `mimalloc` garde une réserve de mémoire par fil.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
// Les aides partagées : les listes de polygones, et le module commun des relevés de
// `hadron-assets`, repris tel quel.
#[path = "../../hadron-assets/tests/common/mod.rs"]
mod assets_common;
mod polys;

mod arcade_flow;
mod arcade_frames;
mod arena_frames;
mod arena_select_frames;
mod banner_launch;
mod banner_trace;
mod battle_data_bottom;
mod battle_data_bottom_frames;
mod battle_data_flow;
mod battle_data_replay;
mod battle_data_top;
mod battle_data_top_frames;
mod battle_view_draw;
mod brush_contest_frames;
mod brush_flow;
mod bullet_frames;
mod combo_films;
mod credits_frames;
mod cube_frames;
mod data_clear_frames;
mod day1_fight_frames;
mod day1_flow;
mod day1_map_frames;
mod day1_movie_frames;
mod demo_flow;
mod demo_frames;
mod duel;
mod end_exit;
mod end_frames;
mod end_lower;
mod end_panel;
mod end_retry;
mod end_timeline;
mod fingerprint;
mod foe_shots;
mod free_battle_flow;
mod free_battle_frames;
mod free_setup_frames;
mod fusion_lower;
mod garage_cus_flow;
mod garage_cus_frames;
mod garage_cus_oam;
mod garage_cus_view_draw;
mod garage_data_flow;
mod garage_data_frames;
mod garage_data_oam;
mod garage_data_view_draw;
mod garage_demo_flow;
mod garage_dio_flow;
mod garage_dio_frames;
mod garage_dio_input;
mod garage_dio_oam;
mod garage_dio_place;
mod garage_dio_view_draw;
mod garage_flow;
mod garage_frames;
mod garage_menu_fuzz;
mod garage_oam;
mod garage_polish_flow;
mod garage_polish_frames;
mod garage_polish_joints;
mod garage_polish_oam;
mod garage_polish_ray;
mod garage_polish_view_draw;
mod garage_replay;
mod garage_test_fire_flow;
mod garage_view_draw;
mod hud_film;
mod hud_timing;
mod hurt_hud;
mod item_shop_frames;
mod items_bottom;
mod items_flow;
mod items_replay;
mod items_top;
mod items_top_frames;
mod items_view_draw;
mod kiosk_flow;
mod ko_pixels;
mod last_screens_wide;
mod launch_frames;
mod loadout;
mod lower_action;
mod map_edges;
mod map_film;
mod map_frames;
mod map_robo;
mod map_tween;
mod map_visit_frames;
mod mission_check_frames;
mod mission_flow;
mod mission_frames;
mod movie_frames;
mod name_entry_frames;
mod notes_bottom;
mod notes_flow;
mod notes_loop;
mod notes_replay;
mod notes_top;
mod npc_garage_frames;
mod par;
mod parts_shop_frames;
mod pause_film;
mod polygon_assembly;
mod polygon_list;
mod rank_screen;
mod raster_bands;
mod ready_frames;
mod reload_flow;
mod save_frames;
mod save_window;
mod setup;
mod shop_flow;
mod software_frames;
mod sound_judge;
mod stairs_frames;
mod story_movie_frames;
mod survive_flow;
mod system_bottom;
mod system_flow;
mod system_map_frames;
mod system_replay;
mod system_top;
mod teleport_frames;
mod title_bottom;
mod title_flow;
mod title_replay;
mod title_top;
mod tobe_frames;
mod top_screen;
mod tween_frames;
mod vertex_colors;
mod widescreen;
