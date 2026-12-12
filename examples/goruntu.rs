//! Ekransız görüntü: pencere açmadan GPUI'nin başsız çizicisiyle ekranı PNG'ye alır.
//! `cargo run --release --example goruntu -- <çıktı-dizini>` → `koyu.png`, `acik.png`, `ayar.png`, `oneri.png`,
//! `akilli.png` (?acik), `etiket.png` (?#ev), `gizli.png` (kilitli #gizli not).
use gpui_kit::{AppContext as _, HeadlessAppContext, Task, assets::Assets, test::TestWindowExt as _};
use not_sohbeti::{
    M, U,
    ekran::{Durum, pencere_ac},
};

fn ready<T: 'static>(task: Task<T>) -> T {
    use std::future::Future as _;
    let mut task = std::pin::pin!(task);
    match task.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(o) => o,
        std::task::Poll::Pending => unreachable!("görev bitmedi"),
    }
}

fn dolu(dizin: &std::path::Path) -> U {
    let mut u = U::yeni(dizin);
    let mut gir = |s: &str| {
        let t = format!("{}{s}", u.taslak());
        let _ = u.guncelle(M::Yaz(t));
        let _ = u.guncelle(M::Gonder);
    };
    gir("Kira dekontunu muhasebeye ilettim 😀");
    gir(":sabitle");
    gir("Site kapı şifresi: 4829#");
    gir(":sabitle");
    gir("#🛒 Market");
    gir("Akşam market\n- [x] Süt (2 litre)\n- [ ] Salkım domates 1 kg\n- [ ] Filtre kahve");
    gir("Ev kira IBAN\nTR42 0006 2000 1234 5678 9012 34");
    gir("https://docs.rs/gpui");
    gir("Diş hekimi perşembe 14:30, Bağdat Caddesi");
    gir(":hatirlat yarın 14:30");
    u
}

fn main() {
    let cikti = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let gecici = std::env::temp_dir().join(format!("not-goruntu-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&gecici);
    for (ad, koyu, ayar, oneri) in [
        ("koyu", true, false, false),
        ("acik", false, false, false),
        ("ayar", true, true, false),
        ("oneri", false, false, true),
        ("akilli", true, false, false),
        ("etiket", false, false, false),
        ("gizli", false, false, false),
    ] {
        let dizin = gecici.join(ad);
        let _ = std::fs::create_dir_all(&dizin);
        let mut u = dolu(&dizin);
        let mut m = |m: M| {
            let _ = u.guncelle(m);
        };
        // Başsız pencere açık görünümde başlar; `:tema` görünümü zorlar (varsayılan koyu sayılır).
        for _ in 0..(if koyu { 2 } else { 1 }) {
            m(M::Yaz(":tema".into()));
            m(M::Gonder);
        }
        if ayar {
            m(M::Yaz(":ayarlar".into()));
            m(M::Gonder);
        }
        if oneri {
            m(M::Yaz(":".into()));
        }
        match ad {
            "akilli" => m(M::Yaz("?acik".into())),
            "etiket" => {
                for n in ["Salı toplantısı #iş #ev/mutfak", "Fayans seç #ev/banyo"] {
                    m(M::Yaz(n.into()));
                    m(M::Gonder);
                }
                m(M::Yaz("?#ev".into()));
            }
            "gizli" => {
                m(M::Yaz("#gizli".into()));
                m(M::Gonder);
                m(M::Yaz("Kasa şifresi ve yedek kodlar".into()));
                m(M::Gonder);
            }
            _ => {}
        }
        let mut cx = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            std::sync::Arc::new(Assets),
            gpui_kit::platform::current_headless_renderer,
        );
        cx.update(gpui_kit::init);
        let acilis = cx.update(|cx| {
            let durum = cx.new(|_| Durum::yeni(u));
            pencere_ac(durum, false, cx)
        });
        cx.run_until_parked();
        let (handle, _) = ready(acilis).unwrap_or_else(|e| unreachable!("{e}"));
        cx.update_window(handle, |_, window, cx| window.render_frame(cx)).unwrap_or_default();
        let r = cx.capture_screenshot(handle).unwrap_or_else(|e| unreachable!("{e}"));
        let yol = cikti.join(format!("{ad}.png"));
        r.save(&yol).unwrap_or_else(|e| unreachable!("{e}"));
        println!("{}", yol.display());
    }
}
