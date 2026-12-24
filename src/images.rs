//! Arka plan görsel yükleyici: kanal avatarları (kare, 176×176) ve
//! video küçük resimleri (16:9, 320×180).
//!
//! İstekler bir kanal üzerinden işçi thread'lere iletilir; sonuçlar her karede
//! `poll` ile toplanıp `egui::TextureHandle` olarak önbelleğe alınır.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::http;

const AVATAR_SIZE: u32 = 176;
const THUMB_W: u32 = 320;
const THUMB_H: u32 = 180;
/// Kolajdaki büyük (hero/geniş) döşemeler için yüksek çözünürlüklü küçük resim.
const THUMB_BIG_W: u32 = 640;
const THUMB_BIG_H: u32 = 360;
const WORKERS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Avatar,
    Thumb,
    ThumbBig,
}

impl Kind {
    fn key(self, url: &str) -> String {
        match self {
            Kind::Avatar => format!("avatar:{}", crate::youtube::shrink_avatar_url(url)),
            Kind::Thumb => format!("thumb:{url}"),
            Kind::ThumbBig => format!("thumbbig:{url}"),
        }
    }
}

struct Request {
    url: String,
    kind: Kind,
}

type Loaded = (String, Option<ColorImage>);

pub struct ImageLoader {
    req_tx: Sender<Request>,
    res_rx: Receiver<Loaded>,
    requested: HashSet<String>,
    textures: HashMap<String, Option<TextureHandle>>,
}

impl ImageLoader {
    pub fn new(ctx: &egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<Request>();
        let (res_tx, res_rx) = mpsc::channel::<Loaded>();
        let req_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for _ in 0..WORKERS {
            let req_rx = req_rx.clone();
            let res_tx = res_tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                loop {
                    let req = {
                        let guard = match req_rx.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        match guard.recv() {
                            Ok(r) => r,
                            Err(_) => break,
                        }
                    };
                    let key = req.kind.key(&req.url);
                    let img = fetch(&req.url, req.kind);
                    let _ = res_tx.send((key, img));
                    ctx.request_repaint();
                }
            });
        }
        Self {
            req_tx,
            res_rx,
            requested: HashSet::new(),
            textures: HashMap::new(),
        }
    }

    /// Tamamlanan yüklemeleri dokuya çevirir; her karede çağrılmalıdır.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((key, img)) = self.res_rx.try_recv() {
            let handle = img
                .map(|i| ctx.load_texture(format!("spark-img:{key}"), i, TextureOptions::LINEAR));
            self.textures.insert(key, handle);
        }
    }

    /// Yüklenmiş dokuyu döndürür; yoksa isteği kuyruğa ekler ve `None` döner.
    pub fn avatar(&mut self, url: &str) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        let key = Kind::Avatar.key(url);
        if let Some(t) = self.textures.get(&key) {
            return t.clone();
        }
        if self.requested.insert(key) {
            let _ = self.req_tx.send(Request {
                url: url.to_string(),
                kind: Kind::Avatar,
            });
        }
        None
    }

    /// Video küçük resmi (16:9) için aynı işleyiş.
    pub fn thumb(&mut self, url: &str) -> Option<TextureHandle> {
        self.request(url, Kind::Thumb)
    }

    /// Yüksek çözünürlüklü (640×360) küçük resim; kolajın büyük döşemeleri için.
    pub fn thumb_big(&mut self, url: &str) -> Option<TextureHandle> {
        self.request(url, Kind::ThumbBig)
    }

    fn request(&mut self, url: &str, kind: Kind) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        let key = kind.key(url);
        if let Some(t) = self.textures.get(&key) {
            return t.clone();
        }
        if self.requested.insert(key) {
            let _ = self.req_tx.send(Request {
                url: url.to_string(),
                kind,
            });
        }
        None
    }
}

fn fetch(url: &str, kind: Kind) -> Option<ColorImage> {
    let bytes = http::get_bytes(url).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = match kind {
        Kind::Avatar => img.resize_to_fill(
            AVATAR_SIZE,
            AVATAR_SIZE,
            image::imageops::FilterType::Lanczos3,
        ),
        Kind::Thumb => img.resize_to_fill(THUMB_W, THUMB_H, image::imageops::FilterType::Lanczos3),
        Kind::ThumbBig => img.resize_to_fill(
            THUMB_BIG_W,
            THUMB_BIG_H,
            image::imageops::FilterType::Lanczos3,
        ),
    };
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    Some(ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw()))
}
