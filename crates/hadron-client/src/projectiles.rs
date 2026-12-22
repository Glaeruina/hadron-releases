//! Les objets lancés dessinés par la puce imitée : les balles et leurs traînées (Phase 9,
//! sous-étape 5, EXP-046 ; [projectiles.md]).
//!
//! Image : une balle, c'est une petite figurine (le modèle `BLT_…` que nomme la fiche du
//! pistolet), tournée comme une fléchette dans le sens de son vol. Derrière certaines, un tube
//! en losange tendu entre quatre des 64 dernières places de la balle (comme des traces de pas
//! dans la neige), qui finit en pointe et change de couleur d'un bout à l'autre.
//!
//! Ce que fait le jeu (`GunTrailDraw`, `0x020FB634`, appelée par `UpdateGun` pour chaque case
//! non libre, juste après le pas de cette case) `[CRA][code lu, EXP-046]` :
//! 1. si la balle vole : le modèle, base = `RotX(tangage) × RotY(lacet)` de sa direction, sa
//!    position, échelle de la phase (tranche + 0x04) ; `GlbFlushP`, puis « un matériau, un
//!    morceau » avec le numéro de polygone 5 + numéro de la case ;
//! 2. la traînée (`DrawFloor`, `0x020FBD60`), si la phase en a une.
//!
//! Place dans la liste : après le Robo qui tire et son ombre, avant l'autre Robo
//! `[CRA][CONFIRMÉ EXP-046]` (relevé `bullet_draw.lua`).
//!
//! [projectiles.md]: ../../../docs/re/systems/projectiles.md

use anyhow::Context;
use hadron_assets::{VideoMemory, plain_file, read_sheet};
use hadron_formats::{
    BOMB_SIZE, Bomb as BombSheet, GUN_SIZE, Gun as GunSheet, MatColorAnimation, POD_SIZE,
    Pod as PodSheet, Shot, TexSrtAnimation, read_animations, read_mat_color_animations,
    read_tex_srt_animations,
};
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::Rgb5;
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};
use hadron_raster::assembly::Mode;
use hadron_rom::Rom;
use hadron_sim::arena::Debris;
use hadron_sim::bomb::{Blast, Bomb, ShellState};
use hadron_sim::effects::{ChargeGlow, RoboEffects, WallHit};
use hadron_sim::gun::{Bullet, BulletState, Gun, ShotKind, TRAIL_POINTS};
use hadron_sim::pod::{Pod, PodState};
use hadron_sim::pose::Clip;

use crate::software::{
    Block, BoneMove, Drawable, Look, Sender, play_one_shape, play_program, send_shadow, with_alpha,
    with_lights_and_id,
};
use hadron_assets::gun_sheet;

/// La rotation « comme une fléchette » d'un objet qui file dans la direction `d` (balles,
/// obus) : `MTX_Concat33(RotX(tangage), RotY(lacet))`, d'abord le tangage, puis le lacet
/// `[CRA][code lu : GunTrailDraw, DrawBombs]`.
fn dart_rotation(d: Vec3) -> [i32; 9] {
    // Le lacet : l'angle de la direction vue d'en haut (`FX_Atan2(x, z)`).
    let yaw = Angle::atan2(d.x, d.z);
    // Le tangage : la longueur à plat (chaque carré arrondi à part, comme le jeu), puis
    // `FX_Atan2(−y, longueur à plat)`.
    let flat = (d.x.mul_round(d.x) + d.z.mul_round(d.z)).sqrt();
    let pitch = Angle::atan2(-d.y, flat);
    Matrix33::rot_x(pitch.sin(), pitch.cos())
        .concat(Matrix33::rot_y(yaw.sin(), yaw.cos()))
        .0
}

/// La rotation autour de la seule verticale, du lacet de `d` (les pods, `DrawPods`).
fn yaw_rotation(d: Vec3) -> [i32; 9] {
    let yaw = Angle::atan2(d.x, d.z);
    Matrix33::rot_y(yaw.sin(), yaw.cos()).0
}

/// La puce après la base envoyée par `GlbFlushP` (comme pour le corps des Robos : `pose`) :
/// mode 2, identité, `MTX_MULT_4x3` (rotation et position), puis l'échelle sur les trois axes.
pub(crate) fn base(rotation: [i32; 9], position: Vec3, scale: i32) -> GeometryEngine {
    base_xyz(rotation, position, [scale; 3])
}

/// Comme [`base`], avec une échelle par axe (les boules d'explosion : x et z = rayon / 5,
/// y = hauteur / 5).
pub(crate) fn base_xyz(rotation: [i32; 9], position: Vec3, scale: [i32; 3]) -> GeometryEngine {
    let (r, t) = (rotation, position.raw());
    let mut ge = GeometryEngine::default();
    ge.set_mode(2);
    ge.identity();
    ge.mult_4x3(&[
        r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], t[0], t[1], t[2],
    ]);
    ge.scale(scale);
    ge
}

/// Ce que le dessin lit d'une phase de vol (une tranche de la fiche).
#[derive(Clone, Copy, Debug)]
struct PhaseLook {
    /// Tranche + 0x04 : l'échelle du modèle (fx32).
    scale: i32,
    /// Tranche + 0x00 (le « nez », fx32) : la demi-largeur de la traînée, avant `>> 8`.
    width: i32,
    /// Tranche + 0x08 : le délai d'une balle arrêtée, qui règle aussi l'écart des anneaux.
    step: u8,
}

/// Le dessin des balles d'un pistolet : son modèle de balle et ce que lit `GunTrailDraw`.
#[derive(Clone, Debug)]
pub(crate) struct GunLook {
    model: Drawable,
    /// Les trois phases du tir au sol, puis du tir en l'air.
    ground: [PhaseLook; 3],
    air: [PhaseLook; 3],
    /// Fiche + 0x9E, 0xA1 : couleurs de départ et d'arrivée (5 bits par canal) ; 0xA4 : alpha.
    trail_start: [u8; 3],
    trail_end: [u8; 3],
    trail_alpha: u8,
}

impl GunLook {
    /// Lit la fiche du pistolet `gun` (nom de fichier : `gun001`) et range la texture de son
    /// modèle de balle dans `vram`.
    pub(crate) fn load(rom: &Rom, gun: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let sheet: GunSheet =
            read_sheet(rom, &gun_sheet(gun), GUN_SIZE).with_context(|| format!("fiche {gun}"))?;
        let path = format!("model_lo/gun_bullet/{}.nsbmdlz", sheet.bullet_model_name());
        let phases = |shot: &Shot| {
            // `each_ref` : on emprunte les trois tranches sans les copier ni les déplacer.
            shot.ranges.each_ref().map(|r| PhaseLook {
                scale: r.bullet_scale,
                width: r.nose,
                step: r.stop_time,
            })
        };
        Ok(Self {
            model: Drawable::load(rom, &path, vram)?,
            ground: phases(&sheet.ground),
            air: phases(&sheet.air),
            trail_start: sheet.trail_start,
            trail_end: sheet.trail_end,
            trail_alpha: sheet.trail_alpha,
        })
    }

    /// La phase de vol où en est `bullet`.
    fn phase(&self, bullet: &Bullet) -> Option<PhaseLook> {
        let phases = match bullet.kind? {
            ShotKind::Ground => &self.ground,
            ShotKind::Air => &self.air,
        };
        phases.get(usize::from(bullet.phase)).copied()
    }

    /// Envoie les balles de `gun`, case par case (0 à 9), comme la boucle d'`UpdateGun` :
    /// chaque case non libre, son modèle (si elle vole) puis sa traînée. `flush_p` : la
    /// projection multipliée par la caméra (`GlbFlushP`).
    pub(crate) fn draw(&self, sender: &mut Sender, flush_p: &Matrix44, gun: &Gun) {
        for bullet in &gun.bullets {
            if bullet.state == BulletState::Free {
                continue;
            }
            let Some(phase) = self.phase(bullet) else {
                continue;
            };
            if bullet.state == BulletState::Flying {
                self.draw_model(sender, flush_p, bullet, phase);
            }
            self.draw_trail(sender, flush_p, bullet, phase);
        }
    }

    /// Le modèle de la balle (seulement en vol).
    fn draw_model(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        bullet: &Bullet,
        phase: PhaseLook,
    ) {
        let rotation = dart_rotation(bullet.direction);
        let mut ge = base(rotation, bullet.position, phase.scale);
        let model = &self.model;
        play_one_shape(&mut ge, &model.model, |call| {
            let Some(material) = model.model.materials.get(usize::from(call.material)) else {
                return;
            };
            // Le matériau du fichier, lampes 0 et 1 allumées (le fichier n'en allume aucune ;
            // comme les pièces des Robos) et numéro de polygone 5 + numéro de la case
            // (`NnsModelSetPolygonId`) : `0n1F00C3` `[CRA][CONFIRMÉ EXP-046]`.
            let look = Look {
                attr: with_lights_and_id(material.polygon_attr, 0b0011, 5 + u32::from(bullet.slot)),
                dif_amb: material.light.diffuse_ambient.0,
                spe_emi: material.light.specular_emission.0,
            };
            sender.send(flush_p, model, call, look);
        });
    }

    /// La couleur de l'anneau `i` : départ + i × ((arrivée − départ) >> 2), canal par canal,
    /// gardée sur 5 bits.
    fn ring_color(&self, i: i32) -> Rgb5 {
        std::array::from_fn(|c| {
            let (a, b) = (i32::from(self.trail_start[c]), i32::from(self.trail_end[c]));
            ((i * ((b - a) >> 2) + a) & 0x1F) as u8
        })
    }

    /// La traînée de `bullet` (`DrawFloor`), si la phase en a une.
    fn draw_trail(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        bullet: &Bullet,
        phase: PhaseLook,
    ) {
        // L'écart entre deux anneaux, en pas de l'historique (division entière du jeu).
        let k = (i32::from(phase.step) + 3) / 4;
        if k == 0 {
            return;
        }
        // `n` : la dernière place écrite dans l'historique (`case + 0x0A` − 1).
        let n = i32::from(bullet.life) - 1;
        let at = |i: i32| bullet.trail[(i & (TRAIL_POINTS as i32 - 1)) as usize];
        // Les places sont ramenées en 1/16 d'unité (`>> 8`) pour tenir dans des sommets de
        // 16 bits ; l'échelle de 256 de la matrice les remet à leur taille.
        let shrink = |v: Vec3| Vec3::from_raw(v.raw().map(|c| c >> 8));
        let head = at(n);
        let origin = shrink(head);

        // La matrice de la traînée : `MTX_PUSH`, `MTX_MULT_4x3` (sans rotation, translation =
        // la dernière place à pleine précision), `MTX_SCALE` 256, …, `MTX_POP`. Sous la
        // matrice laissée par `GlbFlushP` : l'identité, et non la base de la balle dessinée
        // juste avant `[CRA][CONFIRMÉ EXP-046]` (sommets identiques au jeu, balle en vol
        // comprise).
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let h = head.raw();
        ge.mult_4x3(&[4096, 0, 0, 0, 4096, 0, 0, 0, 4096, h[0], h[1], h[2]]);
        ge.scale([256 << 12; 3]);
        let mut clip = *flush_p;
        clip.mult_4x4(&ge.position.0);

        let width = phase.width >> 8;
        let mut direction = Vec3::from_raw([0, 0, 4096]);
        let mut previous: Option<(Vec3, [Vec3; 4])> = None;
        let (start, sent) = (sender.chip.polygons().len(), sender.chip.sent_vertices());
        for i in 0..4 {
            // L'anneau `i` : la place écrite `i × k` pas plus tôt, et celle d'après (pour la
            // direction). Historique trop court : la première place écrite (case 0) ; au-delà,
            // un anneau sans largeur.
            let (here, there, w) = if (i + 1) * k < n {
                (at(n - i * k), Some(at(n - (i + 1) * k)), width)
            } else if i * k < n {
                (at(n - i * k), Some(bullet.trail[0]), width)
            } else {
                (bullet.trail[0], None, 0)
            };
            if let Some(there) = there {
                let d = here - there;
                direction = if d.is_nonzero() {
                    d.normalize()
                } else {
                    Vec3::from_raw([0, 0, 4096])
                };
            }
            let center = shrink(here);
            let mut ring = [center; 4];
            if i < 3 {
                // Le côté `s` : (largeur, 0, 0) tourné du lacet de la direction ; le dessus
                // `u` : `s × direction`. Les quatre coins : + s, − u, − s, + u.
                let side =
                    Vec3::from_raw([w, 0, 0]).rotate_y(Angle::atan2(direction.x, direction.z));
                ring[0] += side;
                ring[2] = Vec3::mul_add(-Fx32::ONE, side, ring[2]);
                let up = side.cross(direction);
                ring[3] += up;
                ring[1] = Vec3::mul_add(-Fx32::ONE, up, ring[1]);
            }
            let ring = ring.map(|v| v - origin);
            // Un tronçon entre l'anneau `i` et le précédent, s'ils ne sont pas au même endroit :
            // quatre quadrilatères, un par côté du losange.
            if let Some((last_center, last)) = previous
                && last_center != center
            {
                self.send_section(sender, &clip, &ring, &last, i);
            }
            previous = Some((center, ring));
        }
        let end = sender.chip.polygons().len();
        sender.blocks.push(Block {
            label: format!("{} : traînée case {}", sender.who, bullet.slot),
            range: start..end,
            sent: sent..sender.chip.sent_vertices(),
        });
    }

    /// Les quatre quadrilatères entre l'anneau `i` (`ring`) et le précédent (`last`), comme
    /// `DrawFloor` : `POLYGON_ATTR` = `0x1F000080 | alpha << 16` (sans lampe, face avant,
    /// numéro 31), sans texture `[CRA][CONFIRMÉ EXP-046]` ; pour chaque côté, deux coins de
    /// l'anneau `i` dans sa couleur, puis deux de l'anneau précédent dans la sienne.
    fn send_section(
        &self,
        sender: &mut Sender,
        clip: &Matrix44,
        ring: &[Vec3; 4],
        last: &[Vec3; 4],
        i: i32,
    ) {
        sender.chip.polygon_attr = 0x1F00_0080 | (u32::from(self.trail_alpha) << 16);
        sender.chip.tex_param = 0;
        let (near, far) = (self.ring_color(i), self.ring_color(i - 1));
        // `VTX_16` : chaque coordonnée gardée sur 16 bits (signés).
        let vtx = |v: Vec3| clip.transform(v.raw().map(|c| i32::from(c as i16)));
        for side in 0..4 {
            let next = (side + 1) % 4;
            sender.chip.begin(Mode::Quads);
            sender.colored_vertex(vtx(ring[side]), near);
            sender.colored_vertex(vtx(ring[next]), near);
            sender.colored_vertex(vtx(last[next]), far);
            sender.colored_vertex(vtx(last[side]), far);
        }
    }
}

// --- Bombes et pods (EXP-046, palier 2) -----------------------------------------------------

/// Ce que partagent les bombes et les pods des deux joueurs : les cibles de visée et les
/// ombres des projectiles (chargées par la préparation de l'arène, `0x020EC2xx` : objets de
/// rendu `+0x1B8` = `TARGET_ROBO`, `+0x230` = `TARGET_ZIMEN`, numéro de polygone 1 ; `+0xC8` =
/// `SHADOW_1P`, `+0x140` = `SHADOW_2P`) `[CRA][code lu, EXP-046]`.
#[derive(Clone, Debug)]
pub(crate) struct ThrowMarks {
    target_robo: Drawable,
    target_ground: Drawable,
    /// L'ombre des projectiles de chaque joueur (objet `+0x06` : 0 nous, 1 l'adversaire).
    shadows: [Drawable; 2],
}

impl ThrowMarks {
    pub(crate) fn load(rom: &Rom, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let model = |name: &str| format!("model_lo/effect/{name}.nsbmdlz");
        Ok(Self {
            target_robo: Drawable::load(rom, &model("TARGET_ROBO"), vram)?,
            target_ground: Drawable::load(rom, &model("TARGET_ZIMEN"), vram)?,
            shadows: [
                Drawable::load(rom, &model("SHADOW_1P"), vram)?,
                Drawable::load(rom, &model("SHADOW_2P"), vram)?,
            ],
        })
    }
}

/// L'apparence d'un modèle d'objet lancé : son matériau, lampes 0 et 1 allumées et numéro de
/// polygone `id` (comme les pièces des Robos et les balles) `[CRA][vérifiée : test, pour les lampes des
/// obus, pods et cibles]`.
fn thrown_look(drawable: &Drawable, material: u8, id: u32) -> Option<Look> {
    let m = drawable.model.materials.get(usize::from(material))?;
    Some(Look {
        attr: with_lights_and_id(m.polygon_attr, 0b0011, id),
        dif_amb: m.light.diffuse_ambient.0,
        spe_emi: m.light.specular_emission.0,
    })
}

/// Le dessin des bombes d'un joueur (`DrawBombs`, `0x020EAECC`) : le modèle de l'obus et ce
/// que lit le dessin dans la fiche.
#[derive(Clone, Debug)]
pub(crate) struct BombLook {
    shell: Drawable,
    /// Bloc + 0x1C, au sol puis en l'air : l'échelle de l'obus (fx32).
    shell_scale: [i32; 2],
    /// Bloc + 0x12 (`lock_on`), au sol puis en l'air : non nul, la cible `TARGET_ROBO`, sinon
    /// `TARGET_ZIMEN`.
    lock_on: [bool; 2],
    /// L'explosion (fiche + 0x30).
    explosion: ExplosionLook,
}

impl BombLook {
    /// Lit la fiche de la bombe `bomb` (nom de fichier : `bomb001`).
    pub(crate) fn load(rom: &Rom, bomb: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let sheet: BombSheet = read_sheet(rom, &format!("perform/bomb/{bomb}.bin"), BOMB_SIZE)
            .with_context(|| format!("fiche {bomb}"))?;
        let path = format!("model_lo/bomb_bullet/{}.nsbmdlz", sheet.shell_model_name());
        Ok(Self {
            shell: Drawable::load(rom, &path, vram)?,
            shell_scale: [sheet.ground.shell_scale, sheet.air.shell_scale],
            lock_on: [sheet.ground.lock_on != 0, sheet.air.lock_on != 0],
            explosion: ExplosionLook::load(rom, &sheet.explosion_name(), vram)?,
        })
    }

    /// Envoie les bombes de `bomb`, au joueur `owner`, comme `DrawBombs` :
    /// 1. pendant la visée (`bombe + 0x10` = 1) : la cible, base sans rotation, échelle 15,0,
    ///    au curseur monté de 1,5, modèle entier ; `TARGET_ROBO` si le bloc du lancer
    ///    (`airborne` : le Robo en l'air, `S + 1` = 2) se verrouille, sinon `TARGET_ZIMEN` ;
    /// 2. chaque case en vol ou posée : l'obus, tourné comme une fléchette, échelle = bloc +
    ///    0x1C × facteur de taille (`case + 0x0A`) >> 8, « un matériau, un morceau », numéro 1 ;
    ///    puis son ombre (`SHADOW_1P` / `_2P`, sans rotation, même échelle) ;
    /// 3. puis, dans une seconde boucle, chaque case qui explose (état 3) : ses boules
    ///    ([`ExplosionLook::draw`], numéros 31 + matériau + rang de l'obus dans sa salve).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        projection: &Matrix44,
        camera: &[i32; 12],
        marks: &ThrowMarks,
        owner: usize,
        bomb: &Bomb,
        airborne: bool,
    ) {
        if bomb.aiming == 1 {
            let mut at = bomb.cursor;
            at.y = Fx32::from_raw(at.y.raw().wrapping_add(0x1800));
            let mut ge = base(Matrix33::IDENTITY.0, at, 15 << 12);
            let target = if self.lock_on[usize::from(airborne)] {
                &marks.target_robo
            } else {
                &marks.target_ground
            };
            // Les cibles sont des panneaux (`TARGET_ROBO` : `0x07`, `TARGET_ZIMEN` : `0x08`) :
            // leur programme a besoin de la caméra du bloc global.
            crate::software::play_program_facing(
                &mut ge,
                &target.model,
                camera,
                |_| BoneMove::Rest,
                |call| {
                    if let Some(look) = thrown_look(target, call.material, 1) {
                        sender.send(flush_p, target, call, look);
                    }
                },
            );
        }
        for shell in &bomb.shells {
            if !matches!(shell.state, ShellState::Flying | ShellState::Laid) {
                continue;
            }
            let block = self.shell_scale[usize::from(shell.air)];
            // `(fx32 × u16) >> 8` : le facteur de taille est un 8.8.
            let scale = block.wrapping_mul(i32::from(shell.size)) >> 8;
            let mut ge = base(dart_rotation(shell.direction), shell.position, scale);
            let model = &self.shell;
            play_one_shape(&mut ge, &model.model, |call| {
                if let Some(look) = thrown_look(model, call.material, 1) {
                    sender.send(flush_p, model, call, look);
                }
            });
            send_shadow(
                sender,
                projection,
                camera,
                &marks.shadows[owner.min(1)],
                Matrix33::IDENTITY.0,
                shell.position.raw(),
                scale,
            );
        }
        for shell in bomb
            .shells
            .iter()
            .filter(|s| s.state == ShellState::Blasting)
        {
            self.explosion
                .draw(sender, flush_p, &shell.blast, u32::from(shell.index));
        }
    }
}

/// Le dessin des pods d'un joueur (`DrawPods`, `0x020F1E5C`).
#[derive(Clone, Debug)]
pub(crate) struct PodLook {
    /// Le modèle du pod du joueur (fiche + 0x30 pour le joueur 1, + 0x40 pour le joueur 2 :
    /// `+0x30 + 16 × joueur`, code lu `0x020F2940`).
    pod: Drawable,
    /// Fiche + 0xF0 : l'échelle du dessin (fx32 ; c'est aussi le rayon de la bulle du pod).
    scale: i32,
    /// L'explosion (fiche + 0x50).
    explosion: ExplosionLook,
}

impl PodLook {
    /// Lit la fiche du pod `pod` (nom de fichier : `pod001`), modèle du joueur `owner`.
    pub(crate) fn load(
        rom: &Rom,
        pod: &str,
        owner: usize,
        vram: &mut VideoMemory,
    ) -> anyhow::Result<Self> {
        let sheet: PodSheet = read_sheet(rom, &format!("perform/pod/{pod}.bin"), POD_SIZE)
            .with_context(|| format!("fiche {pod}"))?;
        let name = if owner == 0 {
            &sheet.model_1p
        } else {
            &sheet.model_2p
        };
        let name = text_of(name);
        Ok(Self {
            pod: Drawable::load(rom, &format!("model_lo/pod_bullet/{name}.nsbmdlz"), vram)?,
            scale: sheet.bubble,
            explosion: ExplosionLook::load(rom, &text_of(&sheet.explosion), vram)?,
        })
    }

    /// Envoie les pods de `pod`, au joueur `owner`, comme `DrawPods` : chaque case en vol, le
    /// modèle entier, tourné du seul lacet de sa direction, échelle = fiche + 0xF0 × facteur de
    /// taille (`case + 0x0A`) >> 8, numéro 1 ; puis son ombre ; puis, dans une seconde boucle,
    /// chaque case qui explose (état 2) : ses boules (numéros 31 + matériau + numéro de la
    /// case, `case + 0x01`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        projection: &Matrix44,
        camera: &[i32; 12],
        marks: &ThrowMarks,
        owner: usize,
        pod: &Pod,
    ) {
        for slot in &pod.slots {
            if slot.state != PodState::Flying {
                continue;
            }
            let scale = self.scale.wrapping_mul(i32::from(slot.size)) >> 8;
            let mut ge = base(yaw_rotation(slot.direction), slot.position, scale);
            let model = &self.pod;
            play_program(
                &mut ge,
                &model.model,
                |_| BoneMove::Rest,
                |call| {
                    if let Some(look) = thrown_look(model, call.material, 1) {
                        sender.send(flush_p, model, call, look);
                    }
                },
            );
            send_shadow(
                sender,
                projection,
                camera,
                &marks.shadows[owner.min(1)],
                Matrix33::IDENTITY.0,
                slot.position.raw(),
                scale,
            );
        }
        for slot in pod.slots.iter().filter(|s| s.state == PodState::Blasting) {
            self.explosion
                .draw(sender, flush_p, &slot.blast, u32::from(slot.index));
        }
    }
}

/// Un nom de fichier rangé sur 16 octets complétés par des `00`.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|&b| b == 0).next().unwrap_or(&[])).into_owned()
}

// --- Explosions (EXP-046, palier 2, pas 2d) -------------------------------------------------

/// Le dessin d'une explosion (`model_lo/explosion/XPL_*`), commun aux bombes et aux pods :
/// le modèle, son animation d'os (`.nsbcalz`) et son animation de texture (`.nsbtalz`).
#[derive(Clone, Debug)]
pub(crate) struct ExplosionLook {
    model: Drawable,
    /// L'animation des os ; `None` : pas de fichier `.nsbcalz` (ou illisible).
    clip: Option<Clip>,
    /// L'animation de texture ; `None` : pas de fichier `.nsbtalz`.
    srt: Option<TexSrtAnimation>,
}

impl ExplosionLook {
    /// Lit l'explosion `name` (`XPL_STAND`) et range ses textures dans `vram`.
    pub(crate) fn load(rom: &Rom, name: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let stem = format!("model_lo/explosion/{name}");
        let model = Drawable::load(rom, &format!("{stem}.nsbmdlz"), vram)?;
        let clip = plain_file(rom, &format!("{stem}.nsbcalz"))
            .ok()
            .and_then(|bytes| {
                let animation = read_animations(&bytes).ok()?.into_iter().next()?;
                hadron_assets::clip_from(&animation, &bytes, &model.model.bones).ok()
            });
        let srt = plain_file(rom, &format!("{stem}.nsbtalz"))
            .ok()
            .and_then(|bytes| read_tex_srt_animations(&bytes).ok()?.into_iter().next());
        Ok(Self { model, clip, srt })
    }

    /// Envoie les boules de `blast`, comme `DrawBombs` / `DrawPods` pour une case qui explose :
    /// pour chaque boule active, chaque matériau `i` du modèle reçoit le numéro de polygone
    /// `31 + i + n` (`n` : le rang de l'obus dans sa salve, `case + 0x02`, ou le numéro de la
    /// case du pod, `case + 0x01`) ; base sans rotation, à son centre, échelle x et z =
    /// cylindre + 0x20 / 5, y = cylindre + 0x24 / 5 (division vers zéro) ; puis le modèle
    /// entier, ses os à l'image de la boule (`boule + 0x1C`), sa texture à `boule + 0x18`
    /// `[CRA][code lu : DrawBombs, DrawPods]`.
    pub(crate) fn draw(&self, sender: &mut Sender, flush_p: &Matrix44, blast: &Blast, n: u32) {
        for ball in blast.balls.iter().filter(|b| b.active) {
            let [radius, height] = ball.cylinder.map(|c| c.raw() / 5);
            let mut ge = base_xyz(Matrix33::IDENTITY.0, ball.center, [radius, height, radius]);
            // Les deux images de la boule : `+0x18` pour l'animation toujours présente (les
            // os : toutes les explosions ont un `.nsbcalz`), `+0x1C` pour la facultative (la
            // texture : `XPL_D`, `XPL_F`… n'en ont pas ; le jeu vérifie qu'elle existe)
            // `[CRA][code lu : DrawBombs ; rôles déduits des fichiers]`. Image de l'animation
            // de texture = compteur >> 12 (`TexSrtAnimCalc`).
            let frame = ball.draw_frame.raw();
            let srt_frame = (ball.draw_frame_copy.raw() >> 12) as u16;
            let clip = self.clip.as_ref();
            let srt = self.srt.as_ref();
            let model = &self.model;
            play_program(
                &mut ge,
                &model.model,
                |b| match clip {
                    Some(c) if usize::from(b) < c.joints.len() => {
                        BoneMove::Animated(c.joint(usize::from(b), frame))
                    }
                    _ => BoneMove::Rest,
                },
                |call| {
                    let Some(m) = model.model.materials.get(usize::from(call.material)) else {
                        return;
                    };
                    let id = (31 + u32::from(call.material) + n) & 0x3F;
                    // Lampes 0 et 1 allumées, comme tous les objets lancés (`…C3`, `…83`
                    // relevés) `[CRA][mesuré EXP-046]`.
                    let look = Look {
                        attr: with_lights_and_id(m.polygon_attr, 0b0011, id),
                        dif_amb: m.light.diffuse_ambient.0,
                        spe_emi: m.light.specular_emission.0,
                    };
                    // L'animation de texture du matériau, cherchée par son nom
                    // (`TexSrtAnimBind`).
                    let frame_srt = srt
                        .and_then(|a| a.materials.iter().find(|t| t.name == m.name))
                        .map(|t| t.at(srt_frame));
                    sender.send_animated(flush_p, model, call, look, frame_srt);
                },
            );
        }
    }
}

// --- Effets du Robo (EXP-046, docs/re/systems/effects.md) -----------------------------------

/// Un modèle d'effet animé (`model_lo/effect/<nom>`) : modèle, animation de texture et, s'il y
/// en a, de squelette.
#[derive(Clone, Debug)]
pub(crate) struct AnimatedModel {
    model: Drawable,
    clip: Option<Clip>,
    srt: Option<TexSrtAnimation>,
    /// L'animation de couleur des matériaux (`.nsbmalz` : `charge`, `SB_OFF`…).
    mat: Option<MatColorAnimation>,
    /// Les lampes allumées : 0 et 1 pour les effets du Robo `[CRA][mesuré EXP-046]` ;
    /// `None` : celles du matériau du fichier (débris de caisse, EXP-047).
    lights: Option<u32>,
    /// Le numéro de polygone imposé au modèle (`NnsModelSetPolygonId` : 10 pour `SB_BG`,
    /// EXP-051) ; `None` : celui de chaque matériau.
    id: Option<u32>,
}

impl AnimatedModel {
    pub(crate) fn load(rom: &Rom, name: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let stem = format!("model_lo/effect/{name}");
        let path = |ext: &str| format!("{stem}.{ext}lz");
        Ok(Self {
            lights: Some(0b0011),
            ..Self::load_files(rom, path, vram)?
        })
    }

    /// Le modèle d'une archive d'arène (`stage/stageKIBAKO.lz` : `stg.nsbmd`, `stg.nsbca`…).
    fn load_archive(rom: &Rom, archive: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        Self::load_files(rom, |ext: &str| format!("{archive}/stg.{ext}"), vram)
    }

    /// Le modèle et ses animations, chaque fichier nommé par `path(extension)` (`nsbmd`,
    /// `nsbca`, `nsbta`, `nsbma`) ; une animation absente est sautée.
    fn load_files(
        rom: &Rom,
        path: impl Fn(&str) -> String,
        vram: &mut VideoMemory,
    ) -> anyhow::Result<Self> {
        let model = Drawable::load(rom, &path("nsbmd"), vram)?;
        let clip = plain_file(rom, &path("nsbca")).ok().and_then(|bytes| {
            let animation = read_animations(&bytes).ok()?.into_iter().next()?;
            hadron_assets::clip_from(&animation, &bytes, &model.model.bones).ok()
        });
        let srt = plain_file(rom, &path("nsbta"))
            .ok()
            .and_then(|bytes| read_tex_srt_animations(&bytes).ok()?.into_iter().next());
        let mat = plain_file(rom, &path("nsbma"))
            .ok()
            .and_then(|bytes| read_mat_color_animations(&bytes).ok()?.into_iter().next());
        Ok(Self {
            model,
            clip,
            srt,
            mat,
            lights: None,
            id: None,
        })
    }

    /// Envoie le modèle entier à l'image `frame` (fx32, la même pour ses animations), base
    /// déjà posée dans `ge` ; ses panneaux regardent la caméra `camera`. Matériaux du fichier,
    /// lampes 0 et 1 allumées `[CRA][mesuré EXP-046]`. Une animation de couleur remplace
    /// `DIF_AMB`, `SPE_EMI` et l'alpha ; un alpha de 0 : le matériau n'est pas dessiné
    /// (`SbcMaterialSetup`, `SbcDrawPiece`) `[CRA][code lu]`.
    fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        ge: &mut GeometryEngine,
        frame: i32,
    ) {
        self.draw_at(sender, flush_p, camera, ge, frame, frame);
    }

    /// Comme [`AnimatedModel::draw`], le squelette à l'image `frame` et les animations de
    /// matériau et de texture à l'image `other` (fx32) : deux horloges à part (le halo de
    /// charge, [`ChargeGlow`]).
    fn draw_at(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        ge: &mut GeometryEngine,
        frame: i32,
        other: i32,
    ) {
        self.draw_full(sender, flush_p, camera, ge, frame, other, None);
    }

    /// Comme [`AnimatedModel::draw`], l'opacité de tous ses matériaux imposée à `alpha`
    /// (`MdlSetAlpha`, `0x020A6E70` : la fumée du lancement, EXP-053).
    pub(crate) fn draw_with_alpha(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        ge: &mut GeometryEngine,
        frame: i32,
        alpha: Option<u32>,
    ) {
        self.draw_full(sender, flush_p, camera, ge, frame, frame, alpha);
    }

    /// Le cœur des trois : squelette à l'image `frame`, matériau et texture à `other`, opacité
    /// imposée ou non (avant l'animation de couleur, qui la réécrit).
    #[allow(clippy::too_many_arguments)]
    fn draw_full(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        ge: &mut GeometryEngine,
        frame: i32,
        other: i32,
        alpha: Option<u32>,
    ) {
        let (clip, srt, model) = (self.clip.as_ref(), self.srt.as_ref(), &self.model);
        let mat = self.mat.as_ref();
        let srt_frame = (other >> 12) as u16;
        crate::software::play_program_facing(
            ge,
            &model.model,
            camera,
            |b| match clip {
                Some(c) if usize::from(b) < c.joints.len() => {
                    BoneMove::Animated(c.joint(usize::from(b), frame))
                }
                _ => BoneMove::Rest,
            },
            |call| {
                let Some(m) = model.model.materials.get(usize::from(call.material)) else {
                    return;
                };
                let file_attr = alpha.map_or(m.polygon_attr, |a| with_alpha(m.polygon_attr, a));
                // L'animation de couleur du matériau, cherchée par son nom (`MatColorAnimBind`).
                let (light, attr) =
                    match mat.and_then(|a| a.materials.iter().find(|t| t.name == m.name)) {
                        Some(t) => t.at(srt_frame).apply(m.light, file_attr),
                        None => (m.light, file_attr),
                    };
                if (attr >> 16) & 0x1F == 0 {
                    return;
                }
                let look = Look {
                    attr: with_lights_and_id(
                        attr,
                        self.lights.unwrap_or(attr & 0xF),
                        self.id.unwrap_or((attr >> 24) & 0x3F),
                    ),
                    dif_amb: light.diffuse_ambient.0,
                    spe_emi: light.specular_emission.0,
                };
                let frame_srt = srt
                    .and_then(|a| a.materials.iter().find(|t| t.name == m.name))
                    .map(|t| t.at(srt_frame));
                sender.send_animated(flush_p, model, call, look, frame_srt);
            },
        );
    }
}

/// La rotation qui porte la direction `from` sur la direction `to` (`0x02033BBC`) : les deux
/// ramenées à une longueur de 1 ; axe = leur produit vectoriel, normalisé ; angle = arc
/// cosinus de leur produit scalaire (`VEC_AngleRaw`) ; rotation autour de l'axe
/// (`MTX_RotAxis33`). Axe nul : directions égales, l'identité ; opposées, un demi-tour autour
/// de `from × (from + (0,5 ; 0,75 ; 1,0))` (sinus 0 et cosinus −1 passés en dur par le jeu, ceux
/// d'un demi-tour de la table : vérifié, code lu à 0x02033BBC) ; sinon l'identité `[CRA][code lu]`.
fn rotation_to(from: Vec3, to: Vec3) -> [i32; 9] {
    let (a, b) = (from.normalize(), to.normalize());
    let axis = a.cross(b);
    if !axis.is_nonzero() {
        if a == b {
            return Matrix33::IDENTITY.0;
        }
        if a == -b {
            let [x, y, z] = a.raw();
            let helper = Vec3::from_raw([x + 0x2000, y + 0x3000, z + 0x4000]);
            let axis = from.cross(helper).normalize();
            let half = Angle::HALF;
            return Matrix33::rot_axis(axis, half.sin(), half.cos()).0;
        }
        return Matrix33::IDENTITY.0;
    }
    let angle = Angle::acos(a.dot(b));
    Matrix33::rot_axis(axis.normalize(), angle.sin(), angle.cos()).0
}

/// Les modèles des effets du Robo (`LoadRoboEffectNames`), par genre de la liste, et
/// `KABE_HIT` (à part).
#[derive(Clone, Debug)]
pub(crate) struct EffectLooks {
    kinds: [Option<AnimatedModel>; 6],
    wall: AnimatedModel,
    /// Le halo de charge (`E + 0x5A0`), dessiné hors de la liste.
    charge: AnimatedModel,
}

impl EffectLooks {
    pub(crate) fn load(rom: &Rom, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let mut kinds: [Option<AnimatedModel>; 6] = Default::default();
        for (slot, name) in kinds.iter_mut().zip(hadron_assets::EFFECT_MODELS) {
            if let Some(name) = name {
                *slot = Some(AnimatedModel::load(rom, name, vram)?);
            }
        }
        let wall = AnimatedModel::load(rom, hadron_assets::WALL_HIT_MODEL, vram)?;
        let charge = AnimatedModel::load(rom, hadron_assets::CHARGE_MODEL, vram)?;
        Ok(Self {
            kinds,
            wall,
            charge,
        })
    }

    /// Envoie les effets du carnet `effects`, du plus récent au plus ancien, comme
    /// `DrawRoboEffects` : base sans rotation, échelle de l'effet, sa place ; `GlbFlushP` ;
    /// le modèle entier à l'image de l'effet `[CRA][code lu]`.
    pub(crate) fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        effects: &RoboEffects,
    ) {
        for effect in &effects.list {
            let Some(look) = self.kinds[effect.kind.raw() as usize].as_ref() else {
                continue;
            };
            let mut ge = base(Matrix33::IDENTITY.0, effect.position, effect.scale.raw());
            look.draw(sender, flush_p, camera, &mut ge, effect.frame.raw());
        }
        // Puis le `KABE_HIT` en cours (durée ≠ 0) : tourné pour porter (0, 0, 1) sur sa
        // direction, échelle 8,0, à sa place, à son image `[CRA][code lu : DrawRoboEffects]`.
        let wall = &effects.wall;
        if wall.life != 0 {
            let rotation = rotation_to(Vec3::from_raw([0, 0, 0x1000]), wall.direction);
            let mut ge = base(rotation, wall.position, WallHit::SCALE.raw());
            self.wall
                .draw(sender, flush_p, camera, &mut ge, wall.frame.raw());
        }
    }

    /// Envoie le halo de charge au point `point`, à ses images `glow`, comme `ChargeEffect`
    /// (`0x020F06C8`) : base sans rotation (`MTX_Identity33`), échelle 1,0, translation au
    /// point ; `GlbFlushP` ; le modèle entier (un panneau tourné vers l'écran), son squelette à
    /// l'image de la case `+0x64` et son matériau à celle de `+0x6C` `[CRA][code lu]`.
    pub(crate) fn draw_charge(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        point: Vec3,
        glow: ChargeGlow,
    ) {
        let mut ge = base(Matrix33::IDENTITY.0, point, 0x1000);
        self.charge.draw_at(
            sender,
            flush_p,
            camera,
            &mut ge,
            glow.skeleton.raw(),
            glow.material.raw(),
        );
    }
}

// --- Les objets de la scène de la Fusion pure (EXP-051, palier 2) ---------------------------

/// Un des trois objets de la scène de la Fusion pure, chargés au début du combat
/// (`LoadEffectProps`, `0x020EC2E8`) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prop {
    /// `SB_BG` (objet `+0x398`) : le fond, un panneau à l'animation de couleur (`.nsbma` en
    /// `+0x64` ; son `.nsbca` n'est pas attaché), numéro de polygone 10.
    Backdrop,
    /// `SB_SHINE` (objet `+0x320`) : l'éclat, squelette (`+0x64`) et couleur (`+0x6C`),
    /// numéro de polygone 11.
    Shine,
    /// `SB_RING` (objet `+0x2A8`) : les anneaux, squelette (`+0x64`) et couleur (`+0x6C`).
    Ring,
}

/// Les modèles des trois objets de la scène.
#[derive(Clone, Debug)]
pub(crate) struct SceneLooks {
    backdrop: AnimatedModel,
    shine: AnimatedModel,
    ring: AnimatedModel,
}

impl SceneLooks {
    pub(crate) fn load(rom: &Rom, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        Ok(Self {
            // Le fond : son matériau seul est animé (son squelette reste au repos).
            backdrop: AnimatedModel {
                id: Some(10),
                clip: None,
                ..AnimatedModel::load(rom, "SB_BG", vram)?
            },
            shine: AnimatedModel {
                id: Some(11),
                ..AnimatedModel::load(rom, "SB_SHINE", vram)?
            },
            ring: AnimatedModel::load(rom, "SB_RING", vram)?,
        })
    }

    fn model(&self, prop: Prop) -> &AnimatedModel {
        match prop {
            Prop::Backdrop => &self.backdrop,
            Prop::Shine => &self.shine,
            Prop::Ring => &self.ring,
        }
    }

    /// La longueur, en images, des deux animations de l'objet `prop` (cases `+0x64` et
    /// `+0x6C` : 0 si la case est vide) : le squelette, sinon la couleur, en `+0x64` ; la
    /// couleur des anneaux en `+0x6C` (`RenderObjAddAnim`, genres 4 et 2).
    pub(crate) fn lengths(&self, prop: Prop) -> [u16; 2] {
        let m = self.model(prop);
        let skeleton = m.clip.as_ref().map(|c| c.frame_count);
        let color = m.mat.as_ref().map(|a| a.frame_count);
        match (skeleton, color) {
            (Some(s), Some(c)) => [s, c],
            (Some(s), None) => [s, 0],
            (None, Some(c)) => [c, 0],
            (None, None) => [0, 0],
        }
    }

    /// Envoie l'objet `prop` comme `DrawPropAt` (`0x020EA1C4`), `at` = (place, échelle) : base
    /// de cette échelle sur les trois axes, sans rotation, translation à la place ;
    /// `GlbFlushP` ; le modèle entier,
    /// aux images `frames` de ses cases `+0x64` et `+0x6C` (voir [`SceneLooks::lengths`])
    /// `[CRA][code lu]`.
    pub(crate) fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        prop: Prop,
        at: (Vec3, i32),
        frames: [i32; 2],
    ) {
        let (position, scale) = at;
        let m = self.model(prop);
        let mut ge = base(Matrix33::IDENTITY.0, position, scale);
        // Squelette et couleur : la case `+0x64` porte le squelette s'il y en a un, sinon la
        // couleur ; la case `+0x6C`, la couleur des anneaux.
        let (skeleton, color) = match (m.clip.is_some(), m.mat.is_some()) {
            (true, true) => (frames[0], frames[1]),
            (true, false) => (frames[0], 0),
            _ => (0, frames[0]),
        };
        m.draw_at(sender, flush_p, camera, &mut ge, skeleton, color);
    }
}

// --- Débris des caisses (EXP-047, palier 4) --------------------------------------------------

/// Les débris d'une caisse cassée (`stageKIBAKO` ou `stageICE` : une explosion et cinq éclats,
/// tous en panneaux), dessinés juste après le décor (`DrawArena`, `0x02025ED8`–`0x02025F98`).
#[derive(Clone, Debug)]
pub(crate) struct DebrisLook {
    model: AnimatedModel,
}

/// L'échelle de base des débris (`arène + 0x298`, 32,0 sur les trois axes, posée au
/// chargement de l'arène, `0x020270CC`) `[CRA][code lu]`.
const DEBRIS_SCALE: i32 = 0x20000;

impl DebrisLook {
    pub(crate) fn load(rom: &Rom, archive: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        Ok(Self {
            model: AnimatedModel::load_archive(rom, archive, vram)?,
        })
    }

    /// Envoie les débris `debris` comme `DrawArena` `[CRA][code lu ; EXP-047]` : échelle de
    /// base 32,0 ; rotation de base `RotX(tangage) × RotY(lacet)` de la caméra (`cam + 0x70`,
    /// `+0x72` ; `MTX_Concat33`), l'effet entier tourné vers elle ; translation = la place de
    /// la casse ; squelette et texture à l'image de l'horloge ; `GlbFlushP` ; le modèle.
    pub(crate) fn draw(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        angles: (Angle, Angle),
        debris: &Debris,
    ) {
        let (pitch, yaw) = angles;
        let rotation =
            Matrix33::rot_x(pitch.sin(), pitch.cos()).concat(Matrix33::rot_y(yaw.sin(), yaw.cos()));
        let mut ge = base(rotation.0, debris.place, DEBRIS_SCALE);
        let frame = i32::from(debris.frame) << 12;
        self.model.draw(sender, flush_p, camera, &mut ge, frame);
    }
}
