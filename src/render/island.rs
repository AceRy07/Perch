//! Adanın çizimi. Bütün şekiller basit yüzeylerdir, resim dosyası yoktur.

use super::*;
use crate::island::{Island, Item, Kind, Weather, place, radius};

type P = (f32, f32);

const fn rgb(hex: u32) -> [f32; 4] {
    [(hex >> 16 & 255) as f32 / 255.0, (hex >> 8 & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, 1.0]
}

fn mix(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

struct Scene<'a> {
    r: &'a Renderer,
    f: f32,
    /// Saniye; dalga, bulut ve değirmen bununla döner.
    time: f32,
    night: bool,
    /// Kararma: gece ve fırtına renkleri koyulaştırır.
    dark: f32,
}

impl Scene<'_> {
    fn shade(&self, c: [f32; 4]) -> [f32; 4] {
        let mut out = mix(c, rgb(0x141c30), self.dark);
        out[3] = c[3];
        out
    }

    fn poly(&self, points: &[P], c: [f32; 4]) {
        let v = |p: P| Vector2 { x: p.0, y: p.1 };
        self.r.set(self.shade(c), self.f);
        unsafe {
            let made = self.r.target.GetFactory().and_then(|f| f.CreatePathGeometry());
            let Ok(g) = made else { return };
            let Ok(sink) = g.Open() else { return };
            sink.BeginFigure(v(points[0]), D2D1_FIGURE_BEGIN_FILLED);
            for p in &points[1..] {
                sink.AddLine(v(*p));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                self.r.canvas().FillGeometry(&g, &self.r.brush, None);
            }
        }
    }

    fn oval(&self, (x, y): P, rx: f32, ry: f32, c: [f32; 4]) {
        self.r.set(self.shade(c), self.f);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: rx, radiusY: ry };
        unsafe { self.r.canvas().FillEllipse(&e, &self.r.brush) };
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]) {
        self.r.fill(Rect::new(x, y, w, h), 0.0, self.shade(c), self.f);
    }

    fn line(&self, a: P, b: P, width: f32, c: [f32; 4]) {
        self.r.set(self.shade(c), self.f);
        let v = |p: P| Vector2 { x: p.0, y: p.1 };
        unsafe { self.r.canvas().DrawLine(v(a), v(b), &self.r.brush, width, &self.r.round) };
    }

    /// Gölgesiz, kendi ışığı olan parça: pencere, fener.
    fn glow(&self, (x, y): P, rx: f32, ry: f32, c: [f32; 4]) {
        self.r.set(c, self.f);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: rx, radiusY: ry };
        unsafe { self.r.canvas().FillEllipse(&e, &self.r.brush) };
    }

    fn window(&self, x: f32, y: f32, s: f32) {
        let c = if self.night { rgb(0xffd98a) } else { rgb(0x9cd3ee) };
        self.r.fill(Rect::new(x, y, s, s), 1.0, c, self.f);
    }

    fn cloud(&self, x: f32, y: f32, k: f32, c: [f32; 4]) {
        self.oval((x, y), 34.0 * k, 11.0 * k, c);
        self.oval((x - 14.0 * k, y - 7.0 * k), 17.0 * k, 11.0 * k, c);
        self.oval((x + 11.0 * k, y - 10.0 * k), 20.0 * k, 14.0 * k, c);
    }

    fn tree(&self, (x, y): P, k: f32, seed: f32) {
        let sway = (self.time * 0.9 + seed).sin() * 1.2 * k;
        self.rect(x - 1.8 * k, y - 12.0 * k, 3.6 * k, 13.0 * k, rgb(0x7a5230));
        let top = y - 20.0 * k;
        self.oval((x + sway * 0.5, top + 4.0 * k), 10.5 * k, 8.5 * k, rgb(0x3f8f55));
        self.oval((x + sway, top - 4.0 * k), 8.5 * k, 8.0 * k, rgb(0x54ab68));
        self.oval((x + sway - 2.5 * k, top - 6.0 * k), 3.6 * k, 3.0 * k, rgb(0x7cc986));
    }

    fn house(&self, (x, y): P, k: f32, level: u8, seed: usize) {
        let wall = [rgb(0xf0e2c4), rgb(0xe8cfd0), rgb(0xcfdfe8)][seed % 3];
        let roof = [rgb(0xb5533c), rgb(0x7a5a9e), rgb(0x3f7391)][seed / 3 % 3];
        let tall = 13.0 * k * if level > 1 { 1.75 } else { 1.0 };
        let half = 9.5 * k;
        if level > 2 {
            self.rect(x + 3.5 * k, y - tall - 11.0 * k, 3.2 * k, 8.0 * k, rgb(0x8a6a5a));
            for i in 0..3 {
                let up = (self.time * 0.35 + i as f32 / 3.0 + seed as f32 * 0.17).fract();
                let mut c = rgb(0xe6e6ea);
                c[3] = 0.45 * (1.0 - up);
                self.oval((x + 5.0 * k + up * 6.0, y - tall - 12.0 * k - up * 14.0), 2.0 + up * 3.0, 1.8 + up * 2.5, c);
            }
        }
        self.rect(x - half, y - tall, half * 2.0, tall, wall);
        self.poly(&[(x - half - 2.5 * k, y - tall), (x, y - tall - 10.0 * k), (x + half + 2.5 * k, y - tall)], roof);
        self.rect(x - 2.2 * k, y - 7.0 * k, 4.4 * k, 7.0 * k, rgb(0x6d4a33));
        self.window(x - 7.2 * k, y - 9.5 * k, 3.6 * k);
        self.window(x + 3.8 * k, y - 9.5 * k, 3.6 * k);
        if level > 1 {
            self.window(x - 1.8 * k, y - tall + 2.5 * k, 3.6 * k);
        }
    }

    fn flowers(&self, (x, y): P, k: f32, level: u8, seed: usize) {
        self.oval((x, y - 1.5 * k), 11.0 * k, 4.0 * k, rgb(0x4d9a5b));
        let colors = [rgb(0xff8fb3), rgb(0xffd45e), rgb(0xb99cff), rgb(0xff9b6b)];
        for i in 0..4 + level as usize * 2 {
            let a = i as f32 * 2.4 + seed as f32;
            let px = x + a.cos() * 8.0 * k;
            let py = y - 3.5 * k + a.sin() * 2.6 * k + (self.time * 1.3 + a).sin() * 0.5;
            self.oval((px, py), 1.9 * k, 1.9 * k, colors[(i + seed) % 4]);
            self.oval((px, py), 0.7 * k, 0.7 * k, rgb(0xfff6d8));
        }
    }

    fn boat(&self, x: f32, y: f32) {
        let y = y + (self.time * 1.1).sin() * 1.6;
        let tilt = (self.time * 0.8).sin() * 1.2;
        self.line((x, y), (x + tilt, y - 28.0), 1.6, rgb(0x7a5230));
        self.poly(&[(x + 2.0, y - 4.0), (x + tilt + 1.5, y - 27.0), (x + 17.0, y - 5.0)], rgb(0xfdfdfb));
        self.poly(&[(x - 2.0, y - 4.0), (x + tilt - 1.0, y - 23.0), (x - 12.0, y - 5.0)], rgb(0xf0cfc0));
        self.poly(&[(x - 16.0, y - 3.0), (x + 19.0, y - 3.0), (x + 13.0, y + 5.0), (x - 11.0, y + 5.0)], rgb(0xa8553a));
    }

    fn lighthouse(&self, x: f32, y: f32) {
        self.oval((x, y + 3.0), 17.0, 6.0, rgb(0x8d8f96));
        let at = |h: f32, side: f32| (x + side * (7.0 - h * 0.055), y - h);
        for i in 0..4 {
            let (a, b) = (i as f32 * 12.0, (i + 1) as f32 * 12.0);
            let c = if i % 2 == 0 { rgb(0xf5f3ee) } else { rgb(0xd0503f) };
            self.poly(&[at(a, -1.0), at(b, -1.0), at(b, 1.0), at(a, 1.0)], c);
        }
        if self.night {
            let a = self.time * 0.5;
            let mut c = rgb(0xffe9a8);
            c[3] = 0.16;
            let far = (x + a.cos() * 210.0, y - 53.0 + a.sin() * 14.0);
            self.r.set(c, self.f);
            let v = |p: P| Vector2 { x: p.0, y: p.1 };
            unsafe { self.r.canvas().DrawLine(v((x, y - 53.0)), v(far), &self.r.brush, 13.0, &self.r.round) };
        }
        self.glow((x, y - 53.0), 4.6, 4.6, if self.night { rgb(0xffe48a) } else { rgb(0xfff4cf) });
        self.poly(&[(x - 6.5, y - 57.0), (x, y - 65.0), (x + 6.5, y - 57.0)], rgb(0xd0503f));
    }

    fn windmill(&self, x: f32, y: f32) {
        self.poly(&[(x - 9.0, y), (x - 6.0, y - 34.0), (x + 6.0, y - 34.0), (x + 9.0, y)], rgb(0xefe6d6));
        self.poly(&[(x - 8.0, y - 33.0), (x, y - 43.0), (x + 8.0, y - 33.0)], rgb(0x8a5a3c));
        self.window(x - 2.0, y - 20.0, 4.0);
        for i in 0..4 {
            let a = self.time * 0.7 + i as f32 * std::f32::consts::FRAC_PI_2;
            let (dx, dy) = (a.cos(), a.sin());
            let c = (x, y - 33.0);
            let tip = (c.0 + dx * 22.0, c.1 + dy * 22.0);
            self.line(c, tip, 1.4, rgb(0x6d4a33));
            let side = (-dy * 5.0, dx * 5.0);
            let root = (c.0 + dx * 6.0, c.1 + dy * 6.0);
            self.poly(&[root, tip, (tip.0 + side.0, tip.1 + side.1), (root.0 + side.0, root.1 + side.1)], rgb(0xfbf7ee));
        }
    }

    fn castle(&self, x: f32, y: f32) {
        let (stone, dark) = (rgb(0xb9bcc8), rgb(0x9a9dab));
        self.rect(x - 26.0, y - 26.0, 52.0, 26.0, stone);
        for side in [-1.0, 1.0] {
            let tx = x + side * 26.0;
            self.rect(tx - 7.0, y - 40.0, 14.0, 40.0, dark);
            self.poly(&[(tx - 9.0, y - 40.0), (tx, y - 55.0), (tx + 9.0, y - 40.0)], rgb(0x5a6aa8));
            self.window(tx - 2.0, y - 32.0, 4.0);
        }
        for i in 0..5 {
            self.rect(x - 18.0 + i as f32 * 8.0, y - 30.0, 4.0, 5.0, stone);
        }
        self.oval((x, y - 9.0), 6.0, 9.0, rgb(0x5a4030));
        self.rect(x - 6.0, y - 9.0, 12.0, 9.0, rgb(0x5a4030));
        self.line((x, y - 28.0), (x, y - 50.0), 1.4, dark);
        let wave = (self.time * 2.0).sin() * 1.5;
        self.poly(&[(x, y - 50.0), (x + 13.0, y - 46.0 + wave), (x, y - 42.0)], rgb(0xe06a4a));
    }

    /// `big`: ada boşken her şey daha iri görünür.
    fn item(&self, item: &Item, at: P, seed: usize, big: f32) {
        // Küçük fidandan tam boya; yerinde biraz da olsa hep görünür.
        let k = (0.35 + 0.65 * item.grown) * (1.0 + 0.16 * (item.level - 1) as f32) * big;
        match item.kind {
            Kind::House => self.house(at, k, item.level, seed),
            Kind::Tree => self.tree(at, k * 1.05, seed as f32 * 1.7),
            Kind::Flowers => self.flowers(at, k, item.level, seed),
        }
    }
}

impl Renderer {
    /// `r`: sahnenin yeri. `clock`: günün saniyesi.
    pub(super) fn scene(&self, island: &Island, r: Rect, v: &View) {
        let night = !(6 * 3600..20 * 3600).contains(&v.clock);
        let storm = island.weather == Weather::Storm;
        let dark = if night { 0.42 } else { 0.0 } + if storm { 0.26 } else { 0.0 };
        let s = Scene { r: self, f: v.fade, time: v.phase / 4.5, night, dark };
        let horizon = r.y + r.h * 0.42;
        let (sky, low) = match (night, island.weather) {
            (true, Weather::Clear) => (rgb(0x0f1a36), rgb(0x2b3a66)),
            (true, _) => (rgb(0x12161f), rgb(0x262c3a)),
            (false, Weather::Clear) => (rgb(0x4d9fd6), rgb(0xbfe3f2)),
            (false, Weather::Cloudy) => (rgb(0x7c93a6), rgb(0xb9c6cf)),
            (false, Weather::Storm) => (rgb(0x4b5766), rgb(0x7b8896)),
        };
        // Deniz bütün çerçeve; gökyüzü üst kısmın şeritleri.
        self.fill(r, 14.0, s.shade(rgb(0x2f87ad)), v.fade);
        const BANDS: usize = 32;
        for i in 0..BANDS {
            let h = (horizon - r.y) / BANDS as f32;
            let band = Rect::new(r.x, r.y + i as f32 * h, r.w, h + 0.5);
            unsafe { self.canvas().PushAxisAlignedClip(&d2d(band), D2D1_ANTIALIAS_MODE_ALIASED) };
            self.fill(r, 14.0, mix(sky, low, i as f32 / (BANDS - 1) as f32), v.fade);
            unsafe { self.canvas().PopAxisAlignedClip() };
        }
        let inner = Rect::new(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0);
        unsafe { self.canvas().PushAxisAlignedClip(&d2d(inner), D2D1_ANTIALIAS_MODE_ALIASED) };

        if night && island.weather == Weather::Clear {
            for i in 0..40u32 {
                let n = (i * 7 + 3).wrapping_mul(2_654_435_761) >> 8;
                let x = r.x + 10.0 + (n % 997) as f32 / 997.0 * (r.w - 20.0);
                let y = r.y + 8.0 + (n / 997 % 991) as f32 / 991.0 * (horizon - r.y - 20.0);
                let mut c = rgb(0xffffff);
                c[3] = 0.35 + 0.4 * (s.time * 0.9 + i as f32).sin().abs();
                s.glow((x, y), 0.9, 0.9, c);
            }
        }
        if !storm {
            let at = (r.x + r.w - 92.0, r.y + 38.0);
            let (body, halo) = if night { (rgb(0xf1efe2), 0.10) } else { (rgb(0xffdf7a), 0.20) };
            let mut c = body;
            c[3] = halo;
            s.glow(at, 30.0, 30.0, c);
            s.glow(at, 17.0, 17.0, body);
            if night {
                s.glow((at.0 + 7.0, at.1 - 4.0), 14.0, 14.0, mix(sky, low, 0.3));
            }
        }
        let clouds = match island.weather {
            Weather::Clear => 2,
            Weather::Cloudy => 5,
            Weather::Storm => 7,
        };
        for i in 0..clouds {
            let speed = 5.0 + (i % 3) as f32 * 3.0;
            let x = r.x - 60.0 + (i as f32 * 211.0 + s.time * speed) % (r.w + 120.0);
            let mut c = if storm { rgb(0x5d6675) } else { rgb(0xffffff) };
            c[3] = if storm { 0.95 } else { 0.75 };
            s.cloud(x, r.y + 24.0 + (i * 37 % 40) as f32, 0.8 + (i % 3) as f32 * 0.25, c);
        }

        // Dalgalar
        for i in 0..26u32 {
            let row = i % 7;
            let y = horizon + 10.0 + row as f32 * 20.0;
            let x = r.x + (i as f32 * 113.0 + s.time * (6.0 + row as f32 * 2.0)) % r.w;
            let w = 9.0 + row as f32 * 2.5;
            let mut c = rgb(0xd8f1fa);
            c[3] = 0.16 + 0.10 * (s.time + i as f32).sin();
            s.line((x, y), (x + w, y), 1.5, c);
        }

        let center = (r.x + r.w / 2.0, r.y + r.h * 0.63);
        let wide = radius(island.items.len());
        if island.has(0) {
            // Ada en geniş halindeyken de sol alt köşe boş kalır.
            s.boat(r.x + 48.0 + (s.time * 0.05).sin() * 12.0, r.y + r.h - 20.0);
        }
        let pulse = (s.time * 0.8).sin() * 2.0;
        let mut foam = rgb(0xe8f7fc);
        foam[3] = 0.30;
        s.oval((center.0, center.1 + 7.0), wide + 13.0 + pulse, wide * 0.30 + 11.0 + pulse * 0.5, foam);
        s.oval((center.0, center.1 + 6.0), wide + 6.0, wide * 0.30 + 7.0, rgb(0xc9a56b));
        s.oval((center.0, center.1 + 3.0), wide + 4.0, wide * 0.30 + 5.0, rgb(0xe6cd94));
        s.oval(center, wide - 5.0, wide * 0.30 - 1.0, rgb(0x6fb765));
        s.oval((center.0 - wide * 0.1, center.1 - wide * 0.03), wide * 0.78, wide * 0.21, rgb(0x7fc672));

        if island.has(1) {
            s.lighthouse((center.0 + wide + 16.0).min(r.x + r.w - 26.0), center.1 + 4.0);
        }
        // Arkadakiler önce çizilir; büyük yapılar en arkadadır.
        if island.has(3) {
            s.castle(center.0 + 8.0, center.1 - wide * 0.24);
        }
        if island.has(2) {
            s.windmill(center.0 - wide * 0.62, center.1 - wide * 0.17);
        }
        let mut order: Vec<usize> = (0..island.items.len()).collect();
        order.sort_by(|a, b| place(*a).1.total_cmp(&place(*b).1));
        let big = 1.0 + 0.55 * (1.0 - island.items.len() as f32 / 20.0).max(0.0);
        for i in order {
            let (x, y) = place(i);
            s.item(&island.items[i], (center.0 + x, center.1 + y), i, big);
        }

        if storm {
            for i in 0..90u32 {
                let n = (i * 11 + 5).wrapping_mul(2_654_435_761) >> 8;
                let x = r.x + (n % 1009) as f32 / 1009.0 * (r.w + 60.0);
                let fall = ((n / 1009 % 997) as f32 / 997.0 + s.time * (0.9 + (i % 5) as f32 * 0.08)).fract();
                let y = r.y + fall * r.h;
                let mut c = rgb(0xc4d6ea);
                c[3] = 0.42;
                s.line((x, y), (x - 4.0, y + 11.0), 1.1, c);
            }
        }
        unsafe { self.canvas().PopAxisAlignedClip() };
    }
}
