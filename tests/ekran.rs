//! GPUI katmanı: gerçek pencere ve gerçek tuş olaylarıyla (başsız test platformu, ekranda pencere açılmaz).
use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use not_sohbeti::{
    U,
    ekran::{Durum, hazirla, pencere_ac},
    gorunum::Ekran,
};

fn ready<T: 'static>(task: gpui_kit::Task<T>) -> T {
    use std::future::Future as _;
    let mut task = std::pin::pin!(task);
    match task.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(o) => o,
        std::task::Poll::Pending => unreachable!("görev bitmedi"),
    }
}

#[gpui_kit::test]
fn tuslar_yazma_kutusunda_cekirdege_gider(cx: &mut TestAppContext) {
    let t = tempfile::tempdir().unwrap_or_else(|e| unreachable!("{e}"));
    cx.update(|cx| {
        gpui_kit::init(cx);
        hazirla(cx);
    });
    let u = U::yeni(t.path());
    let durum = cx.update(|cx| cx.new(|_| Durum::yeni(u)));
    let acilis = cx.update(|cx| pencere_ac(durum.clone(), false, cx));
    cx.run_until_parked();
    let (pencere, _) = ready(acilis).unwrap_or_else(|e| unreachable!("{e}"));
    let taslak = |cx: &mut TestAppContext| durum.read_with(cx, |d, _| d.u.taslak().to_owned());
    let tus = |cx: &mut TestAppContext, k: &str| {
        cx.update_window(pencere, |_, w, cx| w.press(k, cx)).unwrap_or_default();
        cx.run_until_parked();
    };
    let yaz = |cx: &mut TestAppContext, s: &str| {
        cx.update_window(pencere, |_, w, cx| w.input(s, cx)).unwrap_or_default();
        cx.run_until_parked();
    };
    // Yazılan metin çekirdeğe gider; Enter not olarak kaydeder ve satırı boşaltır.
    yaz(cx, "merhaba");
    assert_eq!(taslak(cx), "merhaba");
    tus(cx, "enter");
    assert_eq!(taslak(cx), "");
    assert!(durum.read_with(cx, |d, _| d.u.var("merhaba")));
    // Shift+Enter alt satır açar, göndermez.
    yaz(cx, "a");
    tus(cx, "shift-enter");
    yaz(cx, "b");
    assert_eq!(taslak(cx), "a\nb");
    tus(cx, "escape");
    assert_eq!(taslak(cx), "");
    // ":" yazınca öneri kutusu açılır; aşağı ok seçimi kaydırır, imleç kutuda kalmaz; Tab tamamlar.
    yaz(cx, ":");
    tus(cx, "down");
    let on = durum.read_with(cx, |d, _| match d.u.gorunum() {
        Ekran::Ana(a) => a.oneri_kutusu.map(|k| k.ogeler.iter().position(|o| o.on)),
        _ => None,
    });
    assert_eq!(on, Some(Some(1)));
    tus(cx, "tab");
    assert_eq!(taslak(cx), ":sil");
    // Esc önce satırı temizler.
    tus(cx, "escape");
    assert_eq!(taslak(cx), "");
    // ⌘J şeride indirir, çekirdek durumu şerit olur.
    tus(cx, "cmd-j");
    assert!(durum.read_with(cx, |d, _| d.u.serit_mi()));
}
