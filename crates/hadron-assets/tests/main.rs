//! Le seul programme de tests d'intégration de `hadron-assets` (intermède « ménage et
//! optimisation », palier 1). Chaque fichier de `tests/` y devient un module : un programme
//! à compiler et à lier au lieu d'un par fichier, et des tests de tous les fichiers lancés en
//! parallèle.
//!
//! Lancer les tests d'un seul fichier : `cargo test -p hadron-assets --test tests arena_motion::`.

// Les fils des tests se disputaient le verrou unique du tas de Windows (intermède, palier 3) :
// `mimalloc` garde une réserve de mémoire par fil.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
// Les aides partagées par plusieurs fichiers : les relevés, la vue du pistolet.
mod common;
mod gun_view;

mod ai_fight;
mod anim_film;
mod arcade;
mod arcade_screen;
mod arena_motion;
mod battle_data_film;
mod battle_data_memory;
mod battle_record;
mod battle_sound;
mod battle_view;
mod bodies;
mod bodies_trace;
mod body_draws;
mod bomb_trace;
mod boss_fusion;
mod brush_contest;
mod cannon_rig;
mod collision_world;
mod content;
mod credits;
mod data_clear;
mod day1_fights;
mod day1_map;
mod day1_movies;
mod demo;
mod dice_pose;
mod dirt_trace;
mod display_names;
mod dive_memory;
mod end_camera;
mod end_lower_memory;
mod end_rewards;
mod exit_trace;
mod film;
mod flight_trace;
mod fusion;
mod garage_cus_memory;
mod garage_cus_view;
mod garage_customize;
mod garage_data;
mod garage_demo;
mod garage_diorama;
mod garage_diorama_memory;
mod garage_film;
mod garage_memory;
mod garage_polish;
mod garage_polish_memory;
mod garage_test_fire;
mod ground_trace;
mod gun_trace;
mod gx_pose;
mod hi_models;
mod items_film;
mod items_memory;
mod items_view;
mod kickoff_trace;
mod kiosk;
mod ko_film;
mod ko_tiles;
mod language;
mod launch;
mod launch_camera;
mod lower_screen;
mod lt01_pose;
mod map_arrive;
mod map_picture;
mod map_sprites;
mod map_table;
mod map_top_memory;
mod map_visit;
mod map_walk;
mod mission_fights;
mod movie_film;
mod name_entry;
mod new_game;
mod notes_film;
mod notes_memory;
mod npc_fight;
mod npc_garage;
mod npc_scene;
mod part_get_memory;
mod part_models;
mod pickup_film;
mod pod_trace;
mod pose_trace;
mod ray_trace;
mod react_film;
mod react_trace;
mod ready_memory;
mod ready_screen;
mod rider_trace;
mod robo;
mod save_map;
mod saved_game;
mod screen_sound;
mod script_cover;
mod script_vm;
mod shop_items;
mod shop_map;
mod shop_memory;
mod shop_parts;
mod shot_film;
mod slide_trace;
mod stage_background;
mod stage_world;
mod stairs_screen;
mod street_camera;
mod survive;
mod sweep_trace;
mod system_film;
mod system_map;
mod system_memory;
mod teleport_scenes;
mod title_film;
mod title_memory;
mod tobe;
mod training;
mod tuning;
mod venue;
mod vram_trace;
mod world_map;
