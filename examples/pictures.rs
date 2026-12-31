//! Draws the pictures of the listing: a scene drawn for them, through the
//! plugin's own code. The mask does not come from a model, there is none yet:
//! it is the shape of the drawn person, given at the size a model would give.
//!
//! cargo run --release --example pictures

use std::path::Path;
use std::sync::Arc;

use background_ai::filter::{Done, Filter};
use background_ai::model::{Mask, ModelSource, NoModel, Segmenter};
use background_ai::settings::{Background, Settings, Stamp};
use background_ai::small::{stretched, Rgb};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

const SIZE: (usize, usize) = (1280, 720);
/// The size of the mask given.
const COARSE: (usize, usize) = (192, 108);

const ROOM: &str = r##"
<rect width="1280" height="720" fill="#b9a58c"/>
<rect y="560" width="1280" height="160" fill="#7d5f45"/>
<rect x="70" y="70" width="330" height="300" rx="6" fill="#f3efe6"/>
<rect x="88" y="88" width="294" height="264" fill="#8fc1de"/>
<path d="M88 300l90-80 70 60 60-40 74 60v52H88z" fill="#5c8f5a"/>
<rect x="230" y="88" width="10" height="264" fill="#f3efe6"/>
<rect x="860" y="60" width="350" height="420" fill="#5a4030"/>
<g fill="#c94f3f"><rect x="880" y="90" width="34" height="100"/><rect x="1010" y="230" width="40" height="100"/></g>
<g fill="#3f7fc9"><rect x="918" y="100" width="28" height="90"/><rect x="1090" y="85" width="36" height="105"/></g>
<g fill="#e0b64a"><rect x="950" y="82" width="40" height="108"/><rect x="890" y="240" width="60" height="90"/></g>
<g fill="#4fa56b"><rect x="1130" y="225" width="46" height="105"/><rect x="960" y="372" width="70" height="88"/></g>
<g fill="#3b2a20"><rect x="860" y="190" width="350" height="12"/><rect x="860" y="330" width="350" height="12"/></g>
<circle cx="1110" cy="410" r="40" fill="#f6e3a1"/>
"##;

const PERSON: &str = r##"
<path d="M330 720c6-150 90-206 230-222h160c140 16 224 72 230 222z" fill="#33415c"/>
<path d="M560 498l80 90 80-90-20-24H580z" fill="#e8b48f"/>
<rect x="586" y="410" width="108" height="100" rx="40" fill="#dca680"/>
<ellipse cx="640" cy="300" rx="112" ry="144" fill="#f0c09a"/>
<path d="M516 320c-20-150 50-210 130-206 96 4 140 80 118 206-10-70-40-110-70-122-50 24-110 20-140 10-22 24-34 60-38 112z" fill="#2b1c18"/>
<g fill="#2b1c18"><circle cx="600" cy="306" r="9"/><circle cx="682" cy="306" r="9"/></g>
<path d="M604 372q36 28 72 0" fill="none" stroke="#a85f4a" stroke-width="8" stroke-linecap="round"/>
<path d="M508 330c-8-190 272-190 264 0" fill="none" stroke="#7c3aed" stroke-width="18"/>
<g fill="#7c3aed"><rect x="488" y="300" width="42" height="80" rx="18"/><rect x="750" y="300" width="42" height="80" rx="18"/></g>
"##;

const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<rect width="512" height="512" rx="112" fill="#0b0a10"/>
<g fill="#7c3aed" opacity=".6"><circle cx="88" cy="112" r="11"/><circle cx="136" cy="112" r="11"/><circle cx="184" cy="112" r="11"/><circle cx="328" cy="112" r="11"/><circle cx="376" cy="112" r="11"/><circle cx="424" cy="112" r="11"/><circle cx="88" cy="176" r="11"/><circle cx="136" cy="176" r="11"/><circle cx="376" cy="176" r="11"/><circle cx="424" cy="176" r="11"/><circle cx="88" cy="240" r="11"/><circle cx="136" cy="240" r="11"/><circle cx="376" cy="240" r="11"/><circle cx="424" cy="240" r="11"/><circle cx="88" cy="304" r="11"/><circle cx="136" cy="304" r="11"/><circle cx="184" cy="304" r="11"/><circle cx="328" cy="304" r="11"/><circle cx="376" cy="304" r="11"/><circle cx="424" cy="304" r="11"/></g>
<circle cx="256" cy="204" r="76" fill="#7c3aed"/>
<path d="M112 420c0-76 62-112 144-112s144 36 144 112z" fill="#7c3aed"/>
</svg>"##;

fn draw(inside: &str, (width, height): (u32, u32)) -> Pixmap {
    let svg = if inside.starts_with("<svg") {
        inside.to_owned()
    } else {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{inside}</svg>"#)
    };
    let tree = Tree::from_str(&svg, &Options::default()).unwrap();
    let mut pixmap = Pixmap::new(width, height).unwrap();
    let scale = width as f32 / tree.size().width();
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
}

/// Gives the drawn person's own shape, whatever the picture.
struct Drawn;

impl ModelSource for Drawn {
    fn stamp(&self) -> (Stamp, Stamp) {
        (None, None)
    }

    fn load(&self) -> Result<Box<dyn Segmenter>, NoModel> {
        Ok(Box::new(Drawn))
    }
}

impl Segmenter for Drawn {
    fn input_size(&self, _: (usize, usize), _: usize) -> (usize, usize) {
        COARSE
    }

    fn segment(&mut self, _: &Rgb) -> Result<Mask, String> {
        let person = draw(PERSON, (SIZE.0 as u32, SIZE.1 as u32));
        let shape = person.pixels().iter().map(|p| f32::from(p.alpha()) / 255.0);
        let shape: Vec<f32> = shape.collect();
        Ok(Mask {
            width: COARSE.0,
            height: COARSE.1,
            data: stretched(&shape, SIZE, COARSE),
        })
    }
}

fn save(rgba: &[u8], (width, height): (usize, usize), name: &str) {
    let file = Path::new("listing").join(name);
    let kind = image::ExtendedColorType::Rgba8;
    image::save_buffer(&file, rgba, width as u32, height as u32, kind).unwrap();
    println!("{}", file.display());
}

fn main() {
    std::fs::write("listing/logo.svg", LOGO).unwrap();
    let logo = draw(LOGO, (512, 512));
    logo.save_png("listing/logo.png").unwrap();

    let camera = draw(&format!("{ROOM}{PERSON}"), (SIZE.0 as u32, SIZE.1 as u32));
    let camera = camera.data().to_vec();
    let folder = std::env::temp_dir().join(format!("or-bg-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A background of the user's: hills at dusk.
    draw(
        r##"<defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="#1b1440"/><stop offset=".6" stop-color="#7c3aed"/><stop offset="1" stop-color="#f59e6c"/></linearGradient></defs>
<rect width="1280" height="720" fill="url(#s)"/><circle cx="960" cy="330" r="70" fill="#ffe2b0"/>
<path d="M0 520l220-150 200 120 240-190 260 210 360-150v360H0z" fill="#2a1a55"/><path d="M0 620l300-110 340 90 300-120 340 110v130H0z" fill="#150d30"/>"##,
        (1280, 720),
    )
    .save_png(folder.join("dusk.png"))
    .unwrap();

    let through = |background: Background| {
        let settings = Settings {
            background,
            blur: 0.6,
            picture: "dusk.png".into(),
            ..Settings::default()
        };
        let mut filter = Filter::new(&folder, Arc::new(Drawn), settings);
        let mut picture = camera.clone();
        assert_eq!(filter.filter(0, 1, SIZE, &mut picture), Done::Filtered);
        picture
    };
    let blurred = through(Background::Blur);
    let replaced = through(Background::Picture);
    let mut removed = through(Background::Transparent);
    // Transparency is shown as squares.
    for (n, pixel) in removed.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let light = (n % SIZE.0 / 24 + n / SIZE.0 / 24).is_multiple_of(2);
        let behind = if light { 70 } else { 45 };
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + behind * (255 - alpha)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    std::fs::remove_dir_all(&folder).unwrap();
    save(&blurred, SIZE, "blur.png");
    save(&replaced, SIZE, "picture.png");
    save(&removed, SIZE, "removed.png");

    // The banner: the four side by side.
    const BANNER: (usize, usize) = (1600, 900);
    const TILE: (usize, usize) = (736, 414);
    let mut banner = [11, 10, 16, 255].repeat(BANNER.0 * BANNER.1);
    for (n, picture) in [&camera, &blurred, &replaced, &removed]
        .into_iter()
        .enumerate()
    {
        let tile = Rgb::shrunk(picture, SIZE, TILE);
        let (left, top) = (48 + (n % 2) * (TILE.0 + 32), 20 + (n / 2) * (TILE.1 + 32));
        for y in 0..TILE.1 {
            for x in 0..TILE.0 {
                let to = ((top + y) * BANNER.0 + left + x) * 4;
                let from = (y * TILE.0 + x) * 3;
                banner[to..to + 3].copy_from_slice(&tile.data[from..from + 3]);
            }
        }
    }
    save(&banner, BANNER, "banner.png");
}
