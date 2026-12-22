//! L'écran DS virtuel : on peint la scène sur une petite image de 256 × 192 pixels (la
//! taille d'un écran de la DS [DS][SOURCE GBATEK]), puis on l'agrandit dans la fenêtre.
//!
//! Image : on dessine sur un timbre-poste, puis on le passe à la photocopieuse en mode
//! « agrandir », sans lisser. Chaque pixel du timbre devient un carré de 3 × 3 (ou 4 × 4…)
//! pixels de la fenêtre : on retrouve les gros pixels nets de la console.
//!
//! Repris du prototype A d'EXP-011 (`viewer-wgpu`, supprimé ; voir le commit `08ad5df`), sans
//! changement de fond.
//!
//! Le facteur d'agrandissement est **entier** dès que la fenêtre le permet : tous les pixels
//! DS ont alors exactement la même taille. Le reste de la fenêtre forme des bandes noires.
//!
//! Deux écrans (Phase 9, EXP-040) : une seconde petite image reçoit l'écran du bas, et une
//! mise en page ([`Layout`], F4) dit où poser chacun : l'un sur l'autre comme sur la console,
//! côte à côte, un grand et un petit, ou le haut seul. La vue ([`View`], Phase 13) y ajoute
//! l'échange des deux écrans et l'agrandissement ajusté (non entier) à la fenêtre.

/// Format de la carte de profondeur (un nombre à virgule par pixel : sa distance).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Taille de l'écran de la DS, en pixels.
pub const DS_WIDTH: u32 = 256;
pub const DS_HEIGHT: u32 = 192;
/// La toile du menu des réglages (13.2), posée par-dessus toute la fenêtre : deux fois la
/// largeur et la hauteur d'un écran DS, en pixels DS.
pub const OVERLAY_WIDTH: u32 = 512;
pub const OVERLAY_HEIGHT: u32 = 384;

/// Couleur des bandes autour de l'image agrandie.
const BORDER: wgpu::Color = wgpu::Color::BLACK;

/// Où poser les deux écrans dans la fenêtre (choix du développeur, 2026-11-19 : empilés par
/// défaut, F4 pour passer à la suivante). Rangée dans le fichier de réglages
/// ([`crate::enhancements`]) sous son nom en minuscules (`screens = "side_by_side"`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Le haut au-dessus du bas, comme sur la console (256 × 384).
    #[default]
    Stacked,
    /// Le haut à gauche, le bas à droite (512 × 192).
    SideBySide,
    /// Le haut seul (256 × 192).
    TopOnly,
    /// Le haut en grand, le bas en petit (moitié) à sa droite, centré en hauteur (384 × 192 ;
    /// Phase 13).
    LargeSmall,
}

impl Layout {
    /// La mise en page suivante (F4).
    pub fn next(self) -> Self {
        match self {
            Layout::Stacked => Layout::SideBySide,
            Layout::SideBySide => Layout::LargeSmall,
            Layout::LargeSmall => Layout::TopOnly,
            Layout::TopOnly => Layout::Stacked,
        }
    }

    /// La mise en page précédente.
    pub fn previous(self) -> Self {
        let mut previous = self.next();
        while previous.next() != self {
            previous = previous.next();
        }
        previous
    }

    /// La taille de l'ensemble, en pixels DS.
    pub fn size(self) -> (u32, u32) {
        match self {
            Layout::Stacked => (DS_WIDTH, 2 * DS_HEIGHT),
            Layout::SideBySide => (2 * DS_WIDTH, DS_HEIGHT),
            Layout::TopOnly => (DS_WIDTH, DS_HEIGHT),
            Layout::LargeSmall => (DS_WIDTH + DS_WIDTH / 2, DS_HEIGHT),
        }
    }

    /// Les rectangles `[x, y, largeur, hauteur]` de l'écran du haut et de celui du bas (`None` :
    /// pas affiché) dans une fenêtre de `width` × `height` pixels : l'ensemble agrandi d'un
    /// facteur entier et centré ([`fit`]), puis coupé en deux.
    pub fn rects(self, width: u32, height: u32) -> [Option<[f32; 4]>; 2] {
        View::from(self).rects(width, height)
    }
}

/// Comment montrer les deux écrans : la mise en page, l'échange (le bas à la place du haut et
/// inversement ; le haut seul devient le bas seul), l'agrandissement ajusté à la fenêtre au lieu
/// d'entier (Phase 13, réglages `swap_screens` et `stretch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub layout: Layout,
    pub swap: bool,
    pub stretch: bool,
    /// L'écran large (13.5) : l'écran du haut à [`WIDE_WIDTH`] pixels DS de large au lieu de
    /// 256 (le bas reste à 256, centré sous lui ou à côté).
    pub wide: bool,
    /// Au large, le haut seul : la bande du HUD « un seul écran » dessous (disposition 4,
    /// [`crate::hud_wide::BAND`] pixels DS ; 13.5).
    pub band: bool,
    /// Les deux images réunies en une seule, lissée ([`DsScreen::film_bind`]) : un film.
    pub film: bool,
}

/// La largeur de l'écran du haut au large, en pixels DS (`hd::WIDE_WIDTH`) ; avec la bande du
/// HUD, [`crate::hd::BAND_WIDTH`].
pub const WIDE_WIDTH: u32 = 342;

impl From<Layout> for View {
    fn from(layout: Layout) -> Self {
        View {
            layout,
            ..View::default()
        }
    }
}

impl View {
    /// La vue sous la feuille `frame` : un HUD « un seul écran » au large montre le haut seul, la bande
    /// dessous pour la disposition 4.
    pub fn under(self, frame: &crate::hud_wide::HudFrame) -> Self {
        if !frame.single_screen || !self.wide {
            return self;
        }
        Self {
            layout: Layout::TopOnly,
            swap: false,
            band: frame.band,
            ..self
        }
    }

    /// Un film au large (13.6, choix du développeur) : ses deux écrans sont les deux moitiés d'une
    /// seule image, collées, sur toute la hauteur de la fenêtre ; du noir de chaque côté.
    pub const FILM: View = View {
        layout: Layout::Stacked,
        swap: false,
        stretch: true,
        wide: false,
        band: false,
        film: true,
    };

    /// La largeur de l'écran du haut au large, en pixels DS : 342, ou 380 avec la bande (380 ×
    /// 214 : le 16:9 de l'écran, sans bandes noires).
    pub fn top_width(self) -> u32 {
        if self.band {
            crate::hd::BAND_WIDTH
        } else {
            WIDE_WIDTH
        }
    }

    /// La taille de l'ensemble, en pixels DS : celle de la mise en page, l'écran du haut élargi
    /// au large.
    pub fn size(self) -> (u32, u32) {
        let (w, h) = self.layout.size();
        if !self.wide || self.swap {
            return (w, h);
        }
        let extra = self.top_width() - DS_WIDTH;
        match self.layout {
            // Le haut au-dessus du bas : l'ensemble a la largeur du haut.
            Layout::Stacked => (self.top_width(), h),
            Layout::TopOnly if self.band => (self.top_width(), h + crate::hud_wide::BAND),
            _ => (w + extra, h),
        }
    }

    /// Les rectangles de l'écran du haut et de celui du bas (voir [`Layout::rects`]).
    pub fn rects(self, width: u32, height: u32) -> [Option<[f32; 4]>; 2] {
        if self.wide && !self.swap {
            return self.wide_rects(width, height);
        }
        let (cw, ch) = self.layout.size();
        let [x, y, w, h] = fit_with(width, height, cw, ch, !self.stretch);
        // Les deux places, la première (la grande, à gauche ou en haut) d'abord.
        let places = match self.layout {
            Layout::Stacked => [Some([x, y, w, h / 2.0]), Some([x, y + h / 2.0, w, h / 2.0])],
            Layout::SideBySide => [Some([x, y, w / 2.0, h]), Some([x + w / 2.0, y, w / 2.0, h])],
            Layout::TopOnly => [Some([x, y, w, h]), None],
            Layout::LargeSmall => {
                // La grande occupe les deux tiers de la largeur ; la petite, moitié de taille,
                // le dernier tiers, centrée en hauteur.
                let (big, small) = (w * 2.0 / 3.0, w / 3.0);
                let small_h = h / 2.0;
                [
                    Some([x, y, big, h]),
                    Some([x + big, y + (h - small_h) / 2.0, small, small_h]),
                ]
            }
        };
        if self.swap {
            [places[1], places[0]]
        } else {
            places
        }
    }

    /// La place de la feuille du HUD « un seul écran » : l'écran du haut au large, et la bande
    /// dessous s'il y en a une ; `None` sans écran du haut au large.
    pub fn hud_rect(self, width: u32, height: u32) -> Option<[f32; 4]> {
        if !self.wide || self.swap {
            return None;
        }
        let [x, y, w, h] = self.rects(width, height)[0]?;
        let band = if self.band {
            h * crate::hud_wide::BAND as f32 / DS_HEIGHT as f32
        } else {
            0.0
        };
        Some([x, y, w, h + band])
    }

    /// Les rectangles au large : comme [`Self::rects`], l'écran du haut [`WIDE_WIDTH`] pixels DS
    /// de large ; l'écran du bas, 256, centré sous le haut quand ils sont empilés.
    fn wide_rects(self, width: u32, height: u32) -> [Option<[f32; 4]>; 2] {
        let (cw, ch) = self.size();
        let [x, y, w, h] = fit_with(width, height, cw, ch, !self.stretch);
        // Un pixel DS dans la fenêtre.
        let (px, py) = (w / cw as f32, h / ch as f32);
        let (top_w, bottom_w, ds_h) = (
            self.top_width() as f32 * px,
            DS_WIDTH as f32 * px,
            DS_HEIGHT as f32 * py,
        );
        match self.layout {
            Layout::Stacked => [
                Some([x, y, top_w, ds_h]),
                Some([x + (top_w - bottom_w) / 2.0, y + ds_h, bottom_w, ds_h]),
            ],
            Layout::SideBySide => [
                Some([x, y, top_w, ds_h]),
                Some([x + top_w, y, bottom_w, ds_h]),
            ],
            Layout::TopOnly => [Some([x, y, top_w, ds_h]), None],
            Layout::LargeSmall => [
                Some([x, y, top_w, ds_h]),
                Some([x + top_w, y + ds_h / 4.0, bottom_w / 2.0, ds_h / 2.0]),
            ],
        }
    }
}

/// La petite image (couleur et profondeur) et de quoi l'agrandir.
pub struct DsScreen {
    /// La petite image elle-même (pour y poser l'image du rastériseur logiciel) et son format.
    color_texture: wgpu::Texture,
    format: wgpu::TextureFormat,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// La recette « recopie agrandie » et ce qu'elle lit (la petite image, au plus proche).
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    /// L'écran du bas : une image toute faite (celle de notre moteur 2D), recopiée puis
    /// agrandie comme celle du haut.
    bottom_texture: wgpu::Texture,
    bottom_bind_group: wgpu::BindGroup,
    /// La toile du menu des réglages ([`OVERLAY_WIDTH`] × [`OVERLAY_HEIGHT`]), lue au plus
    /// proche.
    overlay_texture: wgpu::Texture,
    overlay_bind_group: wgpu::BindGroup,
    /// L'écran du haut de la carte au large ([`WIDE_WIDTH`] × 192, 13.5), lu au plus proche.
    wide_texture: wgpu::Texture,
    /// Lue en pixels francs, puis lissée.
    wide_bind_groups: [wgpu::BindGroup; 2],
    smooth_top: bool,
    /// De quoi lier une autre image (l'écran haute définition, 13.5) : la forme des liaisons et
    /// un échantillonneur lissé (une grande image ramenée à la fenêtre ne crénelle pas).
    layout: wgpu::BindGroupLayout,
    smooth: wgpu::Sampler,
    /// La feuille du HUD « un seul écran » (13.5) et sa liaison (lue lissée), refaites quand sa
    /// taille change ; la recette qui la pose en mélangeant son opacité.
    hud: Option<(wgpu::Texture, wgpu::BindGroup)>,
    hud_pipeline: wgpu::RenderPipeline,
    /// Le même, qui étire la feuille du HUD en gardant ses bords francs.
    sheet_pipeline: wgpu::RenderPipeline,
    /// La zone peinte de la feuille du HUD (pixels de la feuille) : seule elle est mélangée à
    /// l'écran (le reste est transparent ; mélanger toute l'image du haut coûtait à chaque
    /// image).
    hud_painted: Option<[u32; 4]>,
    /// Le compteur d'images (réglage `fps_counter`) : son texte et sa petite image, posée au coin
    /// en haut à droite de l'écran du haut (au large, celui de l'écran entier).
    counter: Option<(String, wgpu::Texture, wgpu::BindGroup)>,
    /// Le cube d'une sauvegarde automatique ([`crate::save_cube`]) : sa clé et sa petite image,
    /// posée en bas à droite de l'écran le plus bas montré.
    save_cube: Option<(u32, wgpu::Texture, wgpu::BindGroup)>,
    /// L'image qui suit le stylet (le chiffon de l'établi, 13.6) : sa clé, sa texture, et le coin
    /// où la poser dans l'image au large (pixels DS).
    sprite: Option<(u32, wgpu::Texture, wgpu::BindGroup)>,
    sprite_at: Option<(f32, f32)>,
    /// L'échantillonneur « au plus proche » (le compteur, ses gros pixels nets).
    nearest: wgpu::Sampler,
}

impl DsScreen {
    /// `format` : celui de la petite image, et aussi celui de la feuille où on l'agrandira.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let sized = |label, format, usage, (width, height)| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = |label, format, usage| sized(label, format, usage, (DS_WIDTH, DS_HEIGHT));
        // La petite image : on y peint (RENDER_ATTACHMENT) ou on y recopie l'image du
        // rastériseur logiciel (COPY_DST), puis on la lit (TEXTURE_BINDING).
        let color_texture = texture(
            "écran DS",
            format,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
        );
        let color = color_texture.create_view(&Default::default());
        let bottom_texture = texture(
            "écran du bas",
            format,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let bottom_view = bottom_texture.create_view(&Default::default());
        let overlay_texture = sized(
            "menu des réglages",
            format,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            (OVERLAY_WIDTH, OVERLAY_HEIGHT),
        );
        let overlay_view = overlay_texture.create_view(&Default::default());
        // L'écran du haut de la carte au large (13.5) : une image toute faite de WIDE_WIDTH pixels.
        let wide_texture = sized(
            "carte au large",
            format,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            (WIDE_WIDTH, DS_HEIGHT),
        );
        let wide_view = wide_texture.create_view(&Default::default());
        let depth = texture(
            "profondeur DS",
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("écran DS"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // « Au plus proche », et bloqué aux bords : pas de mélange avec le côté opposé.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        // Une « liaison » par image : la texture à lire et l'échantillonneur.
        let bind_with = |view: &wgpu::TextureView, sampler: &wgpu::Sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("écran DS"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        let bind = |view: &wgpu::TextureView| bind_with(view, &sampler);
        let bind_group = bind(&color);
        let bottom_bind_group = bind(&bottom_view);
        let overlay_bind_group = bind(&overlay_view);
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let wide_bind_groups = [&sampler, &smooth].map(|s| bind_with(&wide_view, s));

        let shader = device.create_shader_module(wgpu::include_wgsl!("screen.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("écran DS"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // `blend` : `None`, l'image remplace ce qui est dessous ; sinon, mélangée selon son opacité.
        let pipeline_with = |blend: Option<wgpu::BlendState>, fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("agrandissement"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[], // les sommets sont calculés dans le shader
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let over = Some(wgpu::BlendState::ALPHA_BLENDING);
        let pipeline = pipeline_with(None, "fs_main");
        let hud_pipeline = pipeline_with(over, "fs_main");
        let sheet_pipeline = pipeline_with(over, "fs_net");

        Self {
            color_texture,
            format,
            color,
            depth,
            pipeline,
            bind_group,
            bottom_texture,
            bottom_bind_group,
            overlay_texture,
            overlay_bind_group,
            wide_texture,
            wide_bind_groups,
            smooth_top: false,
            layout,
            smooth,
            hud: None,
            hud_pipeline,
            sheet_pipeline,
            hud_painted: None,
            counter: None,
            save_cube: None,
            sprite: None,
            sprite_at: None,
            nearest: sampler,
        }
    }

    /// La liaison d'une autre image à montrer à la place d'un écran ([`Self::present_with`]),
    /// lue lissée.
    pub fn bind_smooth(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("écran haute définition"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
            ],
        })
    }

    /// Un film ([`View::FILM`]) : ses deux moitiés dans une seule image de 256 × 384, lue lissée
    /// (chacune lissée à part laisserait une couture : sa dernière ligne étalée contre le bord).
    pub fn film_bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        top: &[u8],
        bottom: &[u8],
    ) -> wgpu::BindGroup {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("film"),
            size: wgpu::Extent3d {
                width: DS_WIDTH,
                height: 2 * DS_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.write(queue, &texture, &[top, bottom].concat());
        self.bind_smooth(device, &texture.create_view(&Default::default()))
    }

    /// Pose dans la petite image une image déjà faite : `rgba`, 256 × 192 pixels, 4 octets par
    /// pixel (rouge, vert, bleu, opacité), ligne par ligne depuis le haut : celle du
    /// rastériseur logiciel (ADR-0012), à la place d'une peinture par la carte graphique.
    ///
    /// Les octets sont recopiés tels quels (une image sRGB relue puis réécrite en sRGB revient
    /// à l'identique) ; seul l'ordre des canaux suit le format de la feuille (BGRA sous
    /// Windows, le plus souvent).
    pub fn upload(&self, queue: &wgpu::Queue, rgba: &[u8]) {
        self.write(queue, &self.color_texture, rgba);
    }

    /// Pose l'écran du haut `rgba` : une image de 256 pixels de large ([`Self::upload`]), ou de
    /// [`WIDE_WIDTH`] (la carte au large, 13.5 : sa propre texture, à montrer par
    /// [`Self::wide_bind`]) ; rend vrai dans ce second cas.
    pub fn upload_top(&self, queue: &wgpu::Queue, rgba: &[u8]) -> bool {
        let wide = rgba.len() == (WIDE_WIDTH * DS_HEIGHT * 4) as usize;
        if wide {
            self.write(queue, &self.wide_texture, rgba);
        } else {
            self.upload(queue, rgba);
        }
        wide
    }

    /// La liaison de l'écran du haut au large ([`Self::upload_top`]), lue lissée sous la feuille
    /// d'un film (`HudFrame::smooth`).
    pub fn wide_bind(&self) -> &wgpu::BindGroup {
        &self.wide_bind_groups[usize::from(self.smooth_top)]
    }

    /// Pose l'écran du bas (`rgba`, comme [`Self::upload`]).
    pub fn upload_bottom(&self, queue: &wgpu::Queue, rgba: &[u8]) {
        self.write(queue, &self.bottom_texture, rgba);
    }

    /// Pose la toile du menu des réglages (`rgba`, [`OVERLAY_WIDTH`] × [`OVERLAY_HEIGHT`]).
    pub fn upload_overlay(&self, queue: &wgpu::Queue, rgba: &[u8]) {
        self.write(queue, &self.overlay_texture, rgba);
    }

    /// Écrit dans la texture du HUD « un seul écran » le rectangle qui a changé (`frame`, 13.5) ;
    /// une feuille d'une autre taille : une texture neuve (vide). Chaque feuille reçue est écrite,
    /// dans l'ordre ([`crate::hud_wide::HudPainter`]).
    pub fn upload_hud(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &crate::hud_wide::HudFrame,
    ) {
        self.smooth_top = frame.smooth;
        let (width, height) = (frame.width, frame.height);
        let fits =
            (self.hud.as_ref()).is_some_and(|(t, _)| (t.width(), t.height()) == (width, height));
        if !fits {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("HUD un seul écran"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // Dans l'ordre de la feuille (rouge d'abord) : envoyée telle quelle, sans la
                // recopie qui retourne les couleurs pour les feuilles BGRA.
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let bind = self.bind_smooth(device, &texture.create_view(&Default::default()));
            self.hud = Some((texture, bind));
        }
        self.hud_painted = frame.painted;
        let [x, y, w, h] = frame.region;
        if let Some((texture, _)) = &self.hud
            && w > 0
            && h > 0
        {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Le texte du compteur d'images (vide : pas de compteur) ; sa petite image n'est refaite que
    /// quand il change (une fois par seconde).
    pub fn set_counter(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, text: &str) {
        if self
            .counter
            .as_ref()
            .is_some_and(|(shown, ..)| shown == text)
        {
            return;
        }
        let Some((rgba, width, height)) = small_image(text) else {
            self.counter = None;
            return;
        };
        let (texture, bind) = self.small_texture(device, queue, (&rgba, width, height), false);
        self.counter = Some((text.to_owned(), texture, bind));
    }

    /// Le cube d'une sauvegarde automatique : sa clé et sa toile ([`crate::save_cube::SIZE`] de
    /// côté) ; `None` : pas de cube. Sa texture n'est refaite que si la clé change.
    pub fn set_save_cube(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: Option<(u32, &[u8])>,
    ) {
        let Some((key, rgba)) = image else {
            self.save_cube = None;
            return;
        };
        if (self.save_cube.as_ref()).is_none_or(|(shown, ..)| *shown != key) {
            let size = crate::save_cube::SIZE as u32;
            // Lue lissée : réduite de moitié, elle ne crénelle pas.
            let (texture, bind) = self.small_texture(device, queue, (rgba, size, size), true);
            self.save_cube = Some((key, texture, bind));
        }
    }

    /// L'image qui suit le stylet ([`crate::hud_wide::HudSprite`]), son coin en `at` de l'image au
    /// large (pixels DS) ; `None` : pas d'image. Sa texture n'est refaite que si l'image change.
    pub fn set_sprite(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sprite: Option<(&crate::hud_wide::HudSprite, (f32, f32))>,
    ) {
        self.sprite_at = sprite.map(|(_, at)| at);
        let Some((sprite, _)) = sprite else { return };
        if (self.sprite.as_ref()).is_none_or(|(key, ..)| *key != sprite.key) {
            let image = (sprite.rgba.as_slice(), sprite.size.0, sprite.size.1);
            let (texture, bind) = self.small_texture(device, queue, image, true);
            self.sprite = Some((sprite.key, texture, bind));
        }
    }

    /// Une petite image `rgba` (largeur, hauteur) et sa liaison, lue lissée ou au plus proche.
    fn small_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (rgba, width, height): (&[u8], u32, u32),
        smooth: bool,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("petite image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            texture.size(),
        );
        let sampler = if smooth { &self.smooth } else { &self.nearest };
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("petite image"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        (texture, bind)
    }

    /// Peint la toile du menu par-dessus ce que `target` montre déjà, à sa place `rect`
    /// ([`overlay_rect`]), à la taille `zoom` (0 à 1 : la loupe de l'ouverture).
    pub fn present_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        [x, y, w, h]: [f32; 4],
        zoom: f32,
    ) {
        let (zw, zh) = (w * zoom, h * zoom);
        if zw < 1.0 || zh < 1.0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("menu des réglages"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_viewport(x + (w - zw) / 2.0, y + (h - zh) / 2.0, zw, zh, 0.0, 1.0);
        pass.set_bind_group(0, &self.overlay_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn write(&self, queue: &wgpu::Queue, texture: &wgpu::Texture, rgba: &[u8]) {
        let swap = matches!(
            self.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let bytes: Vec<u8> = if swap {
            rgba.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|&[r, g, b, a]| [b, g, r, a])
                .collect()
        } else {
            rgba.to_vec()
        };
        queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.size().width * 4),
                rows_per_image: None,
            },
            texture.size(),
        );
    }

    /// Ouvre une séance de peinture **par-dessus** la petite image (posée par [`Self::upload`]) :
    /// les couleurs sont gardées, seule la profondeur est effacée. Pour peindre ce que le
    /// rastériseur logiciel ne dessine pas encore (balles, HUD maison…).
    pub fn begin_over<'e>(&self, encoder: &'e mut wgpu::CommandEncoder) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("par-dessus"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }

    /// Ouvre une séance de peinture sur la petite image, effacée à la couleur `background`
    /// (et à « très loin » pour la profondeur). On y dessine la scène, puis on la referme
    /// (fin de vie de la passe) avant `present`.
    pub fn begin<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        background: wgpu::Color,
    ) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scène"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }

    /// Recopie les petites images, agrandies, dans `target` (une feuille de `width` × `height`
    /// pixels) selon la vue `view` ; le reste est peint en noir. Sans écran du bas
    /// (`with_bottom` faux : lancement…), sa place reste noire.
    pub fn present(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        view: View,
        with_bottom: bool,
    ) {
        self.present_with(
            encoder,
            target,
            width,
            height,
            view,
            with_bottom,
            [None, None],
            false,
            false,
        );
    }

    /// Comme [`Self::present`], un écran (haut, bas) remplacé par une autre image déjà liée
    /// ([`Self::bind_smooth`]) ; `top_wide` : l'image du haut est au large (la 3D du combat vue
    /// plus large), sinon elle est en 4:3.
    #[allow(clippy::too_many_arguments)]
    pub fn present_with(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        view: View,
        with_bottom: bool,
        instead: [Option<&wgpu::BindGroup>; 2],
        top_wide: bool,
        hud: bool,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("agrandissement"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BORDER),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        // Le « viewport » : le rectangle de la feuille où tombe le dessin. Le grand
        // triangle du shader le remplit exactement. Un par écran.
        let [top, bottom] = view.rects(width, height);
        // Au large, une image du haut en 4:3 (hors combat, ou sans la 3D large) : au centre de son
        // rectangle, des bandes noires de chaque côté (choix du développeur, 2026-12-13).
        let top = top.map(|[x, y, w, h]| {
            if view.wide && !view.swap && !top_wide {
                let narrow = w * DS_WIDTH as f32 / view.top_width() as f32;
                [x + (w - narrow) / 2.0, y, narrow, h]
            } else {
                [x, y, w, h]
            }
        });
        pass.set_pipeline(&self.pipeline);
        // Un film : son image entière, à la place des deux écrans.
        let top = top.map(|[x, y, w, h]| [x, y, w, if view.film { 2.0 * h } else { h }]);
        let screens = [
            (top, instead[0].unwrap_or(&self.bind_group)),
            (
                bottom.filter(|_| with_bottom && !view.film),
                instead[1].unwrap_or(&self.bottom_bind_group),
            ),
        ];
        for (rect, bind_group) in screens {
            let Some([x, y, w, h]) = rect else { continue };
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        // Ce qui se pose dessus, mélangé selon son opacité, dans la même séance.
        pass.set_pipeline(&self.sheet_pipeline);
        // Le HUD « un seul écran » (13.5) : la feuille sur l'écran du haut (et sa bande), le
        // mélange limité à sa zone peinte (un « ciseau »).
        if hud
            && let (Some((texture, bind)), Some([x, y, w, h]), Some([px, py, pw, ph])) =
                (&self.hud, view.hud_rect(width, height), self.hud_painted)
        {
            let (sx, sy) = (w / texture.width() as f32, h / texture.height() as f32);
            let clamp = |v: f32, max: u32| (v.max(0.0) as u32).min(max);
            let (x0, y0) = (
                clamp((x + px as f32 * sx).floor() - 1.0, width),
                clamp((y + py as f32 * sy).floor() - 1.0, height),
            );
            let (x1, y1) = (
                clamp((x + (px + pw) as f32 * sx).ceil() + 1.0, width),
                clamp((y + (py + ph) as f32 * sy).ceil() + 1.0, height),
            );
            if x1 > x0 && y1 > y0 {
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
                pass.set_scissor_rect(0, 0, width, height);
            }
        }
        pass.set_pipeline(&self.hud_pipeline);
        // Le chiffon de l'établi (13.6), par-dessus la feuille ; il peut dépasser de l'image.
        if hud
            && let (Some((_, texture, bind)), Some((dx, dy)), Some([x, y, w, h])) =
                (&self.sprite, self.sprite_at, top)
        {
            let (sx, sy) = (w / view.top_width() as f32, h / DS_HEIGHT as f32);
            let (sw, sh) = (texture.width() as f32 * sx, texture.height() as f32 * sy);
            let edge = |v: f32, max: u32| (v.max(0.0) as u32).min(max);
            let (x0, y0) = (edge(x, width), edge(y, height));
            let (x1, y1) = (edge(x + w, width), edge(y + h, height));
            if x1 > x0 && y1 > y0 {
                pass.set_viewport(x + dx * sx, y + dy * sy, sw, sh, 0.0, 1.0);
                pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
                pass.set_scissor_rect(0, 0, width, height);
            }
        }
        // Le compteur d'images : au coin en haut à droite de l'image du haut montrée, à 2 pixels
        // DS du bord et 1 du haut (au large, le coin de l'écran entier ; une image 4:3 au milieu,
        // hors combat, le sien : avis du développeur, il flottait dans la bande noire).
        if let (Some((_, texture, bind)), Some([x, y, w, h])) = (&self.counter, top) {
            let p = h / DS_HEIGHT as f32;
            let (cw, ch) = (texture.width() as f32 * p, texture.height() as f32 * p);
            pass.set_viewport(x + w - cw - 2.0 * p, y + p, cw, ch, 0.0, 1.0);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
        // Le cube d'une sauvegarde automatique : en bas à droite de l'écran le plus bas montré,
        // là où le jeu pose le sien sur l'écran du bas (un film : son image, haute de deux écrans).
        let lowest = match screens[1].0 {
            Some(rect) => Some((rect, DS_HEIGHT as f32)),
            None => screens[0]
                .0
                .map(|rect| (rect, if view.film { 2.0 } else { 1.0 } * DS_HEIGHT as f32)),
        };
        if let (Some((_, texture, bind)), Some(([x, y, w, h], ds_h))) = (&self.save_cube, lowest) {
            let p = h / ds_h;
            let size = texture.width() as f32 * p * crate::save_cube::SCALE;
            let corner = crate::save_cube::FROM_CORNER * p;
            let (cx, cy) = (x + w - corner, y + h - corner);
            pass.set_viewport(cx - size / 2.0, cy - size / 2.0, size, size, 0.0, 1.0);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Une petite police de 3 × 5 pixels pour le compteur d'images : chaque caractère, 5 lignes de
/// 3 bits (le bit 2 à gauche).
fn small_glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        '.' => [0, 0, 0, 0, 2],
        'f' => [3, 2, 7, 2, 2],
        'p' => [7, 5, 7, 4, 4],
        's' => [3, 4, 2, 1, 6],
        'm' => [0, 7, 7, 5, 5],
        _ => [0; 5],
    }
}

/// L'image de `text` dans la petite police (RGBA, transparente autour) : en blanc avec une ombre
/// noire d'un pixel (lisible sur tous les fonds, sans bandeau) ; `None` pour un texte vide.
pub fn small_image(text: &str) -> Option<(Vec<u8>, u32, u32)> {
    let n = text.chars().count();
    if n == 0 {
        return None;
    }
    let (w, h) = (4 * n, 6);
    let mut rgba = vec![0u8; 4 * w * h];
    for (ink, shift) in [(0u8, 1), (255u8, 0)] {
        for (k, c) in text.chars().enumerate() {
            for (y, bits) in small_glyph(c).iter().enumerate() {
                for x in 0..3 {
                    if bits & (4 >> x) == 0 {
                        continue;
                    }
                    let (px, py) = (4 * k + x + shift, y + shift);
                    if px < w {
                        rgba[4 * (py * w + px)..][..4].copy_from_slice(&[ink, ink, ink, 255]);
                    }
                }
            }
        }
    }
    Some((rgba, w as u32, h as u32))
}

/// Le rectangle `[x, y, largeur, hauteur]` où afficher une image de `cw` × `ch` pixels DS
/// dans une fenêtre de `width` × `height` pixels : agrandie d'un facteur **entier** (le plus
/// grand qui tient), centrée. Si la fenêtre est plus petite, on rétrécit en gardant les
/// proportions.
pub fn fit(width: u32, height: u32, cw: u32, ch: u32) -> [f32; 4] {
    fit_with(width, height, cw, ch, true)
}

/// Comme [`fit`] ; `integer` faux : le plus grand agrandissement qui tient, même non entier
/// (les pixels DS n'ont plus tous la même taille, l'image remplit mieux la fenêtre).
pub fn fit_with(width: u32, height: u32, cw: u32, ch: u32, integer: bool) -> [f32; 4] {
    let scale = (width / cw).min(height / ch);
    let (w, h) = if scale >= 1 && integer {
        ((cw * scale) as f32, (ch * scale) as f32)
    } else {
        let s = (width as f32 / cw as f32).min(height as f32 / ch as f32);
        (cw as f32 * s, ch as f32 * s)
    };
    // Coins arrondis au pixel, pour que chaque pixel DS commence pile sur un pixel.
    let x = ((width as f32 - w) / 2.0).floor();
    let y = ((height as f32 - h) / 2.0).floor();
    [x, y, w, h]
}

/// La place `[x, y, largeur, hauteur]` de la toile du menu des réglages dans une fenêtre de
/// `width` × `height` pixels, sur un écran du PC de `monitor` pixels (`None` : inconnu). Sa
/// taille vient de l'écran, pas de la fenêtre ni de la disposition des écrans du jeu (choix du
/// développeur, 2026-12-13 : lisible partout, surtout en plein écran) : le plus grand facteur
/// entier qui tient dans 80 % de la hauteur de l'écran (et 95 % de sa largeur) ; centrée.
/// Une fenêtre trop petite pour elle : la toile s'y réduit, même d'un facteur non entier.
pub fn overlay_rect(width: u32, height: u32, monitor: Option<[u32; 2]>) -> [f32; 4] {
    let Some([mw, mh]) = monitor else {
        return fit(width, height, OVERLAY_WIDTH, OVERLAY_HEIGHT);
    };
    let k = (mh * 8 / 10 / OVERLAY_HEIGHT)
        .min(mw * 95 / 100 / OVERLAY_WIDTH)
        .max(1);
    let (w, h) = (OVERLAY_WIDTH * k, OVERLAY_HEIGHT * k);
    if w > width || h > height {
        return fit_with(width, height, OVERLAY_WIDTH, OVERLAY_HEIGHT, false);
    }
    let x = ((width - w) / 2) as f32;
    let y = ((height - h) / 2) as f32;
    [x, y, w as f32, h as f32]
}

/// Le facteur d'agrandissement de la fenêtre à son ouverture : le plus grand multiple entier
/// de l'ensemble `layout` qui tient dans 90 % de l'écran du PC (`screen`, en pixels physiques,
/// barre de titre et barre des tâches comprises dans la marge), au moins 1. En pixels
/// physiques, l'image remplit alors exactement la fenêtre, quelle que soit l'échelle de
/// Windows (100 %, 125 %…).
pub fn opening_scale(screen: [u32; 2], view: impl Into<View>) -> u32 {
    let (cw, ch) = view.into().size();
    let fit = |available: u32, ds: u32| available * 9 / 10 / ds;
    fit(screen[0], cw).min(fit(screen[1], ch)).max(1)
}

/// La finesse, les échantillons par pixel, la largeur en pixels DS, les textures lissées.
type HdHow = (u32, u32, u32, bool);

/// Les écrans en haute définition de la fenêtre (13.5) : la 3D redessinée par la carte graphique,
/// puis assemblée avec la photo de l'écran. La fenêtre et les photos des juges passent par ici.
///
/// Image : un peintre qui n'a qu'une toile. Il peint l'écran qui porte une recette et la donne ; un
/// second tableau dans la même image repeindrait par-dessus le premier.
#[derive(Default)]
pub struct HdScreens {
    tools: Option<(crate::hd::HdRenderer, crate::hd::HdCompositor)>,
    /// La dernière 3D redessinée et comment (finesse, échantillons, largeur, textures lissées) : la
    /// fenêtre se redessine bien plus souvent que la 3D ne change. La scène est tenue (un `Arc`) : son
    /// adresse ne peut pas resservir à une autre.
    last: Option<(std::sync::Arc<crate::hd::Hd3d>, HdHow)>,
}

impl HdScreens {
    /// Assemble les écrans `shown` (haut, bas) qui portent une recette dans `recipes`, un seul au
    /// plus ; rend leurs images, à montrer à leur place ([`DsScreen::present_with`]), et si celle
    /// du haut est au large.
    pub fn compose(
        &mut self,
        (device, queue, format): (&wgpu::Device, &wgpu::Queue, wgpu::TextureFormat),
        encoder: &mut wgpu::CommandEncoder,
        screen: &DsScreen,
        settings: &crate::enhancements::Enhancements,
        view: View,
        (shown, recipes): ([&[u8]; 2], &crate::hd::Recipes),
    ) -> ([Option<wgpu::BindGroup>; 2], bool) {
        let mut instead = [None, None];
        let mut top_wide = false;
        if !settings.hd() {
            return (instead, top_wide);
        }
        debug_assert!(
            recipes.iter().flatten().count() < 2,
            "une seule toile : un seul écran porte une recette"
        );
        let (renderer, compositor) = self.tools.get_or_insert_with(|| {
            let compositor = crate::hd::HdCompositor::new(device, format);
            (crate::hd::HdRenderer::new(device), compositor)
        });
        for (k, (recipe, shown)) in recipes.iter().zip(shown).enumerate() {
            let Some(recipe) = recipe else { continue };
            let scene = &recipe.scene;
            let (scale, samples) = (u32::from(settings.resolution), settings.samples());
            // L'écran large (13.5) : la 3D du combat (sa recette porte son derrière au large)
            // vue plus large, le carnet de la puce rejoué (`DrawList::widened`, EXP-077).
            let wide = k == 0 && view.wide && !view.swap && recipe.back_wide.is_some();
            // Sa largeur : 342, ou 380 avec la bande du HUD (13.5).
            let width = if wide { view.top_width() } else { DS_WIDTH };
            top_wide |= wide;
            renderer.smooth_textures = settings.smooth_textures;
            let how = (scale, samples, width, settings.smooth_textures);
            let same = (self.last.as_ref())
                .is_some_and(|(last, h)| std::sync::Arc::ptr_eq(last, scene) && *h == how);
            let scene3d = match renderer.last() {
                Some(texture) if same => texture.clone(),
                _ => {
                    self.last = Some((scene.clone(), how));
                    let widened = wide.then(|| scene.list.widened(256.0 / f64::from(width)));
                    let list = widened.as_ref().unwrap_or(&scene.list);
                    let (vram, control) = (&scene.vram, scene.disp3dcnt);
                    renderer
                        .render(
                            device, queue, encoder, list, vram, control, width, scale, samples,
                        )
                        .clone()
                }
            };
            let composed = compositor.compose(device, queue, encoder, recipe, shown, &scene3d);
            instead[k] = Some(screen.bind_smooth(device, &composed));
        }
        (instead, top_wide)
    }
}

/// L'icône de la fenêtre : celle de `Hadron.exe` (la tête de Hadron en pixels,
/// `hadron-launcher/assets/icone.py`), lue dans son image de 256 pixels.
pub fn window_icon() -> Option<winit::window::Icon> {
    let png = include_bytes!("../../hadron-launcher/assets/icone.png");
    let image = image::load_from_memory(png).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    winit::window::Icon::from_rgba(image.into_raw(), width, height).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_has_the_hadron_icon() {
        assert!(window_icon().is_some());
    }

    use super::*;

    /// La taille du menu des réglages vient de l'écran du PC : ×3 sur 2560 × 1440 (1152 = 80 %
    /// de 1440), ×2 sur 1920 × 1080, ×4 sur 3840 × 2160, la même dans toutes les fenêtres où
    /// elle tient ; une fenêtre trop petite (empilés, 768 × 1152) la réduit à sa largeur.
    #[test]
    fn the_menu_size_comes_from_the_monitor() {
        let qhd = Some([2560, 1440]);
        assert_eq!(
            overlay_rect(2560, 1440, qhd),
            [512.0, 144.0, 1536.0, 1152.0]
        );
        assert_eq!(overlay_rect(1920, 1200, qhd), [192.0, 24.0, 1536.0, 1152.0]);
        assert_eq!(
            overlay_rect(1920, 1080, Some([1920, 1080])),
            [448.0, 156.0, 1024.0, 768.0]
        );
        assert_eq!(overlay_rect(3840, 2160, Some([3840, 2160]))[2], 2048.0);
        // Erreur volontaire : la fenêtre empilée ne la tient pas, elle s'y réduit (×1,5).
        assert_eq!(overlay_rect(768, 1152, qhd), [0.0, 288.0, 768.0, 576.0]);
        // Écran inconnu : comme avant, d'après la fenêtre.
        assert_eq!(overlay_rect(1024, 768, None), fit(1024, 768, 512, 384));
    }

    /// L'écran large : l'écran du haut à 342 pixels DS de large, le bas à 256 (centré dessous
    /// quand ils sont empilés, à côté sinon) ; échangés, la mise en page d'avant.
    #[test]
    fn a_film_fills_the_height_between_black_sides() {
        assert_eq!(
            View::FILM.rects(1920, 1080),
            [
                Some([600.0, 0.0, 720.0, 540.0]),
                Some([600.0, 540.0, 720.0, 540.0])
            ]
        );
    }

    #[test]
    fn the_wide_top_screen_is_342_ds_pixels_wide() {
        let wide = View {
            layout: Layout::Stacked,
            wide: true,
            ..View::default()
        };
        assert_eq!(wide.size(), (342, 384));
        // ×2 exactement : 684 × 768.
        let [top, bottom] = wide.rects(684, 768);
        assert_eq!(top, Some([0.0, 0.0, 684.0, 384.0]));
        assert_eq!(bottom, Some([86.0, 384.0, 512.0, 384.0]));
        let side = View {
            layout: Layout::SideBySide,
            ..wide
        };
        assert_eq!(side.size(), (598, 192));
        assert_eq!(side.rects(598, 192)[1], Some([342.0, 0.0, 256.0, 192.0]));
        let only = View {
            layout: Layout::TopOnly,
            ..wide
        };
        assert_eq!(only.rects(342, 192), [Some([0.0, 0.0, 342.0, 192.0]), None]);
        // Échangés : comme sans l'écran large (le bas, en 4:3, prend la grande place).
        let swapped = View { swap: true, ..only };
        assert_eq!(swapped.rects(256, 192)[1], Some([0.0, 0.0, 256.0, 192.0]));
    }

    /// La bande du HUD « un seul écran » (disposition 4, 13.5) : 22 pixels DS sous l'image du
    /// haut ; la feuille du HUD couvre l'image et sa bande (les autres, l'image seule).
    #[test]
    fn the_hud_band_lies_under_the_wide_top_screen() {
        let band = View {
            layout: Layout::TopOnly,
            wide: true,
            band: true,
            ..View::default()
        };
        // 380 de large avec la bande : 380 × 214, le 16:9.
        assert_eq!(band.size(), (380, 214));
        // ×2 exactement : l'image, puis la bande sous elle.
        assert_eq!(band.rects(760, 428)[0], Some([0.0, 0.0, 760.0, 384.0]));
        assert_eq!(band.hud_rect(760, 428), Some([0.0, 0.0, 760.0, 428.0]));
        // Plein écran 2560 × 1440 (ajusté) : toute la largeur, toute la hauteur (380 × 214 fait
        // 1,7757 contre 1,7778 : un pixel et demi de noir de chaque côté).
        let fit = View {
            stretch: true,
            ..band
        };
        let [x, y, w, h] = fit.hud_rect(2560, 1440).expect("feuille");
        assert!(x.abs() <= 2.0 && y.abs() < 1.0, "{x}, {y}");
        assert!(
            (w - 2560.0).abs() < 4.0 && (h - 1440.0).abs() < 4.0,
            "{w} × {h}"
        );
        let over = View {
            band: false,
            ..band
        };
        assert_eq!(over.hud_rect(684, 384), Some([0.0, 0.0, 684.0, 384.0]));
        assert_eq!(
            View {
                wide: false,
                ..over
            }
            .hud_rect(512, 384),
            None
        );
    }

    #[test]
    fn opening_scale_fits_the_screen() {
        // Haut seul, 1080p : × 5 (1 280 × 960) ; × 6 dépasserait 972 de haut.
        assert_eq!(opening_scale([1920, 1080], Layout::TopOnly), 5);
        assert_eq!(opening_scale([2560, 1440], Layout::TopOnly), 6);
        assert_eq!(opening_scale([3840, 2160], Layout::TopOnly), 10);
        // Empilés (256 × 384), 1080p : × 2 (512 × 768) ; 4K : × 5.
        assert_eq!(opening_scale([1920, 1080], Layout::Stacked), 2);
        assert_eq!(opening_scale([3840, 2160], Layout::Stacked), 5);
        // Côte à côte (512 × 192), 1080p : × 3 (1 536 × 576).
        assert_eq!(opening_scale([1920, 1080], Layout::SideBySide), 3);
        // Très petit écran : jamais moins que × 1.
        assert_eq!(opening_scale([300, 300], Layout::Stacked), 1);
    }

    #[test]
    fn exact_triple_fills_the_window() {
        assert_eq!(fit(768, 576, DS_WIDTH, DS_HEIGHT), [0.0, 0.0, 768.0, 576.0]);
    }

    #[test]
    fn integer_scale_with_borders() {
        // 1 000 × 700 : × 3 tient (768 × 576), × 4 non (1 024 de large) ; bandes autour.
        assert_eq!(
            fit(1000, 700, DS_WIDTH, DS_HEIGHT),
            [116.0, 62.0, 768.0, 576.0]
        );
        // Très large : c'est la hauteur qui limite (× 2 = 384 de haut).
        assert_eq!(
            fit(1920, 400, DS_WIDTH, DS_HEIGHT),
            [704.0, 8.0, 512.0, 384.0]
        );
    }

    #[test]
    fn small_window_shrinks_keeping_4_3() {
        let [_, _, w, h] = fit(128, 500, DS_WIDTH, DS_HEIGHT);
        assert_eq!((w, h), (128.0, 96.0));
    }

    #[test]
    fn layouts_split_the_picture() {
        // Empilés dans 1 024 × 768 : × 2 (512 × 768), centrés en largeur.
        assert_eq!(
            Layout::Stacked.rects(1024, 768),
            [
                Some([256.0, 0.0, 512.0, 384.0]),
                Some([256.0, 384.0, 512.0, 384.0])
            ]
        );
        // Côte à côte dans 1 024 × 384 : × 2, le bas à droite.
        assert_eq!(
            Layout::SideBySide.rects(1024, 384),
            [
                Some([0.0, 0.0, 512.0, 384.0]),
                Some([512.0, 0.0, 512.0, 384.0])
            ]
        );
        assert_eq!(Layout::TopOnly.rects(768, 576)[1], None);
        assert_eq!(Layout::TopOnly.next().next().next().next(), Layout::TopOnly);
        assert_eq!(Layout::Stacked.previous(), Layout::TopOnly);
        assert_eq!(Layout::TopOnly.previous(), Layout::LargeSmall);
    }

    #[test]
    fn large_small_and_swap() {
        // 1 152 × 576 : × 3 de 384 × 192 ; le haut 768 × 576, le bas 384 × 288 centré.
        let view = View::from(Layout::LargeSmall);
        assert_eq!(
            view.rects(1152, 576),
            [
                Some([0.0, 0.0, 768.0, 576.0]),
                Some([768.0, 144.0, 384.0, 288.0])
            ]
        );
        // Échangés : le bas en grand ; le haut seul devient le bas seul.
        let swapped = View { swap: true, ..view };
        assert_eq!(swapped.rects(1152, 576)[1], Some([0.0, 0.0, 768.0, 576.0]));
        let bottom_only = View {
            layout: Layout::TopOnly,
            swap: true,
            stretch: false,
            wide: false,
            band: false,
            film: false,
        };
        assert_eq!(bottom_only.rects(768, 576)[0], None);
    }

    #[test]
    fn stretch_fills_the_window() {
        // 1 000 × 700 : entier × 3 (768 × 576) ; ajusté, toute la hauteur (933 × 700).
        let view = View {
            stretch: true,
            ..View::from(Layout::TopOnly)
        };
        let [_, _, w, h] = view.rects(1000, 700)[0].expect("haut");
        assert_eq!(h, 700.0);
        assert!((w - 933.33).abs() < 0.01);
    }
}
