use deaths_door_tablet::{session::DEFAULT_PORT, settings::data_folder, ui::App};
use gpui::{AppContext as _, TitlebarOptions, WindowOptions};

fn main() {
    let port = std::env::var("PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(DEFAULT_PORT);
    gpui_platform::application().run(move |cx| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let window = cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Death's Door".into()),
                    ..Default::default()
                }),
                app_id: Some("deaths-door".into()),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| App::new(data_folder(), port, window, cx)),
        );
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                eprintln!("deaths-door: can't open a window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
