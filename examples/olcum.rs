//! Açılış ölçümü, pencere açmadan: `NOT_SOHBETI_DIZIN=<dizin> olcum [zaman]`. Defteri açar, ilk görünümü kurar ve
//! başsız çizicide ilk kareyi çizer; `zaman` verilirse zaman makinesini de açar. Süreler milisaniye; en yüksek bellek
//! için `/usr/bin/time -l` ile koş.
use gpui_kit::{AppContext as _, HeadlessAppContext, Task, assets::Assets, test::TestWindowExt as _};
use not_sohbeti::{
    M, U,
    ekran::{Durum, pencere_ac},
};
use std::time::Instant;

fn ready<T: 'static>(task: Task<T>) -> T {
    use std::future::Future as _;
    let mut task = std::pin::pin!(task);
    match task.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(o) => o,
        std::task::Poll::Pending => unreachable!("görev bitmedi"),
    }
}

fn main() {
    let dizin = std::path::PathBuf::from(std::env::var_os("NOT_SOHBETI_DIZIN").unwrap_or_default());
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let mut u = U::yeni(&dizin);
    let ac = ms(t);
    let _ = u.gorunum();
    let gor = ms(t);
    if std::env::args().nth(1).as_deref() == Some("zaman") {
        let z = Instant::now();
        let _ = u.guncelle(M::Yaz(":zaman".into()));
        let _ = u.guncelle(M::Gonder);
        let _ = u.gorunum();
        println!("zaman {:.1} ms", ms(z));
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
    println!("defter {ac:.1} ms · görünüm {gor:.1} ms · ilk kare {:.1} ms", ms(t));
}
