fn main() {
    let ev = std::env::home_dir().unwrap_or_default();
    let dizin = std::env::var_os("NOT_SOHBETI_DIZIN")
        .map_or_else(|| ev.join("Library/Application Support/app.not-sohbeti"), Into::into);
    let disa = std::env::home_dir().map(|h| h.join("Downloads")).filter(|i| i.is_dir());
    let uygulama = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    uygulama.on_reopen(not_sohbeti::ekran::yeniden_ac);
    uygulama.run(move |cx| {
        gpui_kit::init(cx);
        not_sohbeti::ekran::kur(cx, dizin, disa);
    });
}
