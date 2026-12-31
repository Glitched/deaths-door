//! The app without a window, played as fingers and keys would.

use std::time::Duration;

use deaths_door::player::PlayerOut;
use deaths_door_tablet::ui::{Act, App};
use gpui::*;
use serde_json::{Value, json};

pub struct Rig {
    pub cx: TestAppContext,
    pub w: AnyWindowHandle,
    pub app: Entity<App>,
    pub rt: tokio::runtime::Runtime,
    pub port: u16,
}
impl Rig {
    pub fn frame(&mut self) {
        self.cx
            .update_window(self.w, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        self.cx.run_until_parked_with_frame();
    }

    /// Draw until the server has answered and the app shows what it holds.
    pub fn settle(&mut self) {
        for _ in 0..200 {
            self.frame();
            let (busy, shown) = self
                .cx
                .read_entity(&self.app, |a, _| (a.busy(), a.state().map(|s| s.revision)));
            if shown.is_none() && !busy {
                return;
            }
            if !busy && shown.is_some() && shown == self.held() {
                return;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// The revision the server is at, if it is there.
    pub fn held(&self) -> Option<u64> {
        let url = format!("http://127.0.0.1:{}/game/state", self.port);
        self.rt.block_on(async {
            reqwest::get(url).await.ok()?.json::<Value>().await.ok()?["revision"].as_u64()
        })
    }

    /// Settle, then let `times` ticks go by: the main button waits a moment
    /// after what it does has changed.
    pub fn draw(&mut self, times: usize) {
        self.settle();
        for _ in 0..times {
            self.cx.executor().advance_clock(Duration::from_millis(60));
            self.cx.run_until_parked_with_frame();
        }
        self.settle();
    }

    pub fn picture(&mut self) -> (u32, u32, Vec<u8>) {
        let s = self.cx.capture_screenshot(self.w).unwrap();
        let size = s.size();
        (size.width.into(), size.height.into(), s.into_bytes())
    }

    fn moves(&self) -> bool {
        self.cx.read_entity(&self.app, |app, _| app.is_moving())
    }

    /// Let everything come to rest, which it always must.
    fn rest(&mut self) {
        self.draw(4);
        for _ in 0..60 {
            if !self.moves() {
                return;
            }
            self.tick(50);
        }
        panic!("something never stops moving");
    }

    /// Let some time go by, and draw what is there then.
    fn tick(&mut self, ms: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(ms));
        self.frame();
    }

    /// A press, and then what is on the screen after each of `times`, in
    /// milliseconds: `target/out/{name}-0.png` and so on. `./film` shows them side by side.
    pub fn film(&mut self, name: &str, act: Act, times: &[u64]) {
        self.rest();
        let place = self.cx.read_entity(&self.app, |a, _| a.find(&act));
        match place {
            Some(place) => {
                self.touch(TouchPhase::Started, place.center());
                self.tick(40);
                self.touch(TouchPhase::Ended, place.center());
            }
            None => {
                let app = self.app.clone();
                self.cx.update(|cx| app.update(cx, |a, cx| a.act(act, cx)));
            }
        }
        // The server's answer takes no time on the film.
        self.settle();
        let mut now = 0;
        let mut took = Vec::new();
        for (i, time) in times.iter().enumerate() {
            // As often as the tablet draws.
            while now < *time {
                let step = (time - now).min(8);
                let start = std::time::Instant::now();
                self.tick(step);
                took.push(start.elapsed());
                now += step;
            }
            self.save(&format!("{name}-{i}"));
        }
        took.sort();
        if let Some(most) = took.last() {
            println!(
                "{name}: a frame takes {:?}, {most:?} at most",
                took[took.len() / 2]
            );
        }
        self.rest();
    }

    /// A picture once two in a row are the same, as icons load by themselves.
    pub fn shot(&mut self, name: &str) {
        self.rest();
        let mut last = self.picture();
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(12));
            self.frame();
            let next = self.picture();
            let same = next == last;
            last = next;
            if same {
                break;
            }
        }
        self.write(name, last);
        println!(
            "{name}: error {:?}",
            self.cx
                .read_entity(&self.app, |a, _| a.error().map(str::to_owned))
        );
    }

    fn save(&mut self, name: &str) {
        let picture = self.picture();
        self.write(name, picture);
    }

    fn write(&self, name: &str, (w, h, mut b): (u32, u32, Vec<u8>)) {
        for p in b.as_chunks_mut::<4>().0 {
            p.swap(0, 2)
        }
        let file = std::io::BufWriter::new(
            std::fs::File::create(format!("target/out/{name}.png")).unwrap(),
        );
        let png = image::codecs::png::PngEncoder::new_with_quality(
            file,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        image::ImageEncoder::write_image(png, &b, w, h, image::ExtendedColorType::Rgba8).unwrap();
    }

    pub fn act(&mut self, act: Act) {
        let app = self.app.clone();
        self.cx.update(|cx| app.update(cx, |a, cx| a.act(act, cx)));
        self.draw(12);
    }

    pub fn key(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(self.w, keys);
        self.draw(12);
    }

    pub fn touch(&mut self, phase: TouchPhase, position: Point<Pixels>) {
        let e = TouchEvent {
            id: TouchId(1),
            phase,
            position,
            predicted_position: None,
            force: None,
            timestamp: None,
        };
        self.cx
            .update_window(self.w, |_, window, cx| {
                window.dispatch_event(e.to_platform_input(), cx);
            })
            .unwrap();
        self.cx.run_until_parked_with_frame();
    }

    pub fn at(&self, act: &Act) -> Point<Pixels> {
        self.cx
            .read_entity(&self.app, |a, _| a.find(act))
            .unwrap_or_else(|| panic!("{act:?} isn't on the screen"))
            .center()
    }

    pub fn tap(&mut self, act: Act) {
        let p = self.at(&act);
        self.touch(TouchPhase::Started, p);
        self.touch(TouchPhase::Ended, p);
        self.draw(12);
    }

    pub fn post(&self, path: &str, body: Value) {
        self.rt.block_on(async {
            let r = reqwest::Client::new()
                .post(format!("http://127.0.0.1:{}{path}", self.port))
                .json(&body)
                .send()
                .await
                .unwrap();
            let ok = r.status().is_success();
            assert!(ok, "{path} {body} {}", r.text().await.unwrap());
        });
    }

    pub fn game(&mut self, script: &str, players: &[(&str, &str)]) {
        self.post("/game/new", json!({"script_name":script}));
        for (n, r) in players {
            self.post("/characters/add", json!({"name":r}));
            self.post("/players/add", json!({"name":n}));
        }
        self.draw(12);
    }

    pub fn id(&self, name: &str) -> u32 {
        self.player(name, |p| p.id)
    }

    pub fn seat(&self, name: &str) -> Act {
        Act::Seat(self.id(name))
    }

    pub fn step(&self) -> String {
        self.cx.read_entity(&self.app, |a, _| {
            a.state().unwrap().base.current_night_step.clone()
        })
    }

    pub fn go(&mut self, step: &str) {
        self.act(Act::Go(step.into()));
    }
}

impl Rig {
    pub fn new(name: &str, port: u16) -> anyhow::Result<Self> {
        let folder = std::env::current_dir()?.join("target/data").join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all("target/out")?;
        Self::again(name, port)
    }

    pub fn again(name: &str, port: u16) -> anyhow::Result<Self> {
        let folder = std::env::current_dir()?.join("target/data").join(name);
        let cx = TestAppContext::builder()
            .with_text_system(gpui_platform::current_text_system())
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        cx.executor().allow_parking();
        // As large as the tablet's screen, in its pixels.
        let screen = size(px(2261.3333), px(1551.3333));
        let window = cx.open_headless_window(screen, |window, cx| {
            cx.new(|cx| App::new(folder.clone(), port, window, cx))
        })?;
        let scaled = cx.platform().window(window.into()).unwrap();
        scaled.simulate_scale_factor_change(1.5);
        let app = window.entity(&cx)?;
        Ok(Self {
            cx,
            w: window.into(),
            app,
            rt: tokio::runtime::Runtime::new()?,
            port,
        })
    }

    pub fn play(&mut self) {
        self.act(Act::Start);
        self.draw(8);
    }

    pub fn hold(&mut self, act: Act, ms: u64) {
        let p = self.at(&act);
        self.touch(TouchPhase::Started, p);
        self.cx.executor().advance_clock(Duration::from_millis(ms));
        self.draw(1);
        self.touch(TouchPhase::Ended, p);
        self.draw(12);
    }

    pub fn pick(&mut self, name: &str) {
        let s = self.seat(name);
        self.tap(s);
    }

    pub fn main(&mut self) {
        self.draw(4);
        self.tap(Act::Main);
    }

    fn player<T>(&self, name: &str, get: impl FnOnce(&PlayerOut) -> T) -> T {
        self.cx.read_entity(&self.app, |app, _| {
            let mut players = app.state().unwrap().base.players.iter();
            get(players.find(|p| p.name == name).unwrap())
        })
    }

    pub fn alive(&self, name: &str) -> bool {
        self.player(name, |p| p.is_alive)
    }

    pub fn role(&self, name: &str) -> String {
        self.player(name, |p| p.true_character.clone())
    }

    pub fn has(&self, name: &str, what: &str) -> bool {
        self.player(name, |p| p.status_effects.iter().any(|e| e == what))
    }

    pub fn version(&self) -> i64 {
        self.cx
            .read_entity(&self.app, |a, _| a.state().unwrap().base.version)
    }

    pub fn error(&self) -> Option<String> {
        self.cx
            .read_entity(&self.app, |a, _| a.error().map(str::to_owned))
    }
}
