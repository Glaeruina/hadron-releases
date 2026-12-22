//! `hadron-client` : la fenêtre, le clavier et le rendu autour de `hadron-sim`
//! (winit + wgpu, ADR-0007).
//!
//! Image : `hadron-sim` est l'arbitre du match, qui ne voit rien ; le client est la
//! retransmission télé. Il donne les touches à l'arbitre, puis filme le résultat. Il ne
//! décide jamais de rien dans le combat (ADR-0001) : les calculs de rendu sont en `f32`.
//!
//! La partie « bibliothèque » (ce fichier et ses modules) ne crée pas de fenêtre : le test
//! `tests/capture.rs` s'en sert pour peindre dans une image en mémoire et la vérifier. Le
//! programme (`main.rs`) y ajoute la fenêtre.
//!
//! Phase 5, sous-étape 4 : rendu sur un sol plat.

pub mod adventure_flow;
pub mod animation;
pub mod banner;
pub mod battle_data_scene;
pub mod brush_contest;
pub mod enhancements;
// Le banc d'essai n'existe qu'avec la feature `bench` (ADR-0011), comme `#if WITH_EDITOR`.
pub mod arcade_scene;
pub mod arcade_session;
pub mod arena_select_scene;
#[cfg(feature = "bench")]
pub mod bench;
pub mod cell_anim;
pub mod collision;
pub mod controls;
pub mod credits_scene;
pub mod credits_wide;
pub mod data_clear_scene;
pub mod demo_scene;
pub mod ending;
pub mod error_scene;
pub mod film;
pub mod free_battle_scene;
pub mod free_setup_scene;
pub mod garage_data_screens;
pub mod garage_dio;
pub mod garage_dio_screens;
pub mod garage_dio_view;
pub mod garage_hud;
pub mod garage_list;
pub mod garage_polish;
pub mod garage_polish_screens;
pub mod garage_polish_view;
pub mod garage_rename;
pub mod garage_robo;
pub mod garage_scene;
pub mod hd;
pub mod hud2d;
pub mod hud_wide;
pub mod item_shop_scene;
pub mod item_view;
pub mod items_scene;
pub mod key_panel;
pub mod kiosk_session;
pub mod launch;
pub mod launch_looks;
pub mod letters;
pub mod map_cinesco;
pub mod map_dive;
pub mod map_hud;
pub mod map_menu;
pub mod map_panel;
pub mod map_scene;
pub mod menu_text;
pub mod mission_check_scene;
pub mod movie_scene;
pub mod name_entry_scene;
pub mod notes_scene;
pub mod part_get;
pub mod part_view;
pub mod parts_shop_scene;
pub mod pause_menu;
pub mod poly_ids;
pub mod portrait;
pub mod projectiles;
pub mod rank_screen;
pub mod ready_scene;
pub mod render;
pub mod robo;
pub mod rumble;
pub mod save_cube;
pub mod screen;
pub mod settings_menu;
pub mod setup;
pub mod shop_wide;
pub mod shots;
pub mod slot_cards;
pub mod slot_ds;
pub mod slot_picker;
pub mod software;
pub mod speaker;
pub mod stairs_scene;
pub mod survive_panel;
pub mod survive_session;
pub mod survive_widgets;
pub mod system_scene;
pub mod test_fire_scene;
pub mod text;
pub mod text_layer;
pub mod title_menu;
pub mod title_scene;
pub mod title_wide;
pub mod tobe_scene;
pub mod training;
pub mod view;
pub mod viewer_top;
pub mod world_map;
