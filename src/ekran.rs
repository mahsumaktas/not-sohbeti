//! GPUI ekran katmanı: çekirdeğin `Ekran` anlatımını çizer, etkileri (pano, ağ, zamanlayıcı, pencere) yürütür.
//! Boştayken hiçbir şey çizilmez: imleç yanıp sönmez, animasyon yok, zamanlayıcı bir sonraki hatırlatmaya kadar uyur.

use crate::gorunum::{
    AiGovde, AiKarti, Alt, Ana, AyarG, Balon, Bant, Ekran, Katlama, ListeOgesi, ModelG, Oge, OneriKutusu, SagIpucu,
    Satir, Vurgulu, YerelDurum, YerelG, ZamanG, ZamanNot,
};
use crate::sistem::{self, Komut};
use crate::zeka::{self, Saglayici};
use crate::{Ai, Arka, Ayar, Etki, KatIslem, M, TUMU, Tus, U};
use futures::StreamExt as _;
use gpui_kit::component::{
    Theme,
    input::{
        Escape, IndentInline, Input, InputEvent, InputState, MoveDown, MoveLeft, MoveRight, MoveUp, Textarea,
        TextareaState,
    },
    menu::{ContextMenuExt, PopupMenuItem},
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::{path::PathBuf, time::Duration};

actions!(not_sohbeti, [SeritAc, AyarAc, Cikis, KacTusu]);

/// ⌘0 Tümü, ⌘1-9 sıradaki kategori.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = not_sohbeti, no_json)]
struct Sekme(usize);

// ---------------------------------------------------------------- Durum (çekirdek + etkileri yürüten katman)

/// Pencerelere gönderilen olaylar.
pub enum Olay {
    Taslak(String),
    Odak,
    /// Yazma satırına odaklan ve emoji seçicisini aç.
    Palet,
    Serit(bool),
    /// Ayarlardaki anahtar alanını (geri alma geçmişiyle) boşalt.
    AnahtarTemizle,
}

/// Çekirdek ve çalışan arka plan işleri. Pencereden bağımsızdır; şerit kipine geçerken pencere değişir, durum kalır.
pub struct Durum {
    pub u: U,
    ai: Option<Task<()>>,
    zil: Option<Task<()>>,
    /// Genel kısayol: yaşadıkça geçerli.
    _kisayol: Option<global_hotkey::GlobalHotKeyManager>,
    /// Menü çubuğu simgesi: yaşadıkça görünür.
    menu: Option<sistem::MenuCubugu>,
    /// Son iletiden sonra akış en alta kaydırılsın mı.
    alta: bool,
    /// Sıralı arka iş kuyruğu (disk, Anahtar Zinciri); ilk işte kurulur, boşta bekler.
    arka: Option<futures::channel::mpsc::UnboundedSender<Arka>>,
}

impl EventEmitter<Olay> for Durum {}

impl Durum {
    pub fn yeni(u: U) -> Self {
        Self { u, ai: None, zil: None, _kisayol: None, menu: None, alta: true, arka: None }
    }

    pub fn basla(&mut self, cx: &mut Context<Self>) {
        let e = self.u.basla();
        self.uygula(e, cx);
    }

    pub fn gonder(&mut self, m: M, cx: &mut Context<Self>) {
        self.alta = !matches!(
            m,
            M::Sec(_)
                | M::Isaret(..)
                | M::Goster(..)
                | M::Oneri(_)
                | M::Dondur(_)
                | M::DahaEski
                | M::Devami(_)
                | M::Sar(_)
                | M::Ayar(_)
        );
        let e = self.u.guncelle(m);
        self.uygula(e, cx);
        cx.notify();
    }

    /// Yazma kutusunun özel tuşu; `false`: kutu tuşu kendisi işler.
    pub fn tus(&mut self, t: Tus, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.u.tus(t) else { return false };
        self.alta = true;
        self.uygula(e, cx);
        cx.notify();
        true
    }

    fn uygula(&mut self, etkiler: Vec<Etki>, cx: &mut Context<Self>) {
        for e in etkiler {
            match e {
                Etki::Kopya(s) => cx.write_to_clipboard(ClipboardItem::new_string(s)),
                Etki::Ac(u) => cx.open_url(&u),
                Etki::Odak => cx.emit(Olay::Odak),
                Etki::Palet => cx.emit(Olay::Palet),
                Etki::Taslak(s) => cx.emit(Olay::Taslak(s)),
                Etki::Serit(b) => cx.emit(Olay::Serit(b)),
                Etki::AnahtarTemizle => cx.emit(Olay::AnahtarTemizle),
                Etki::Cik => {
                    if let Ok(d) = &self.u.defter {
                        let _ = d.esitle();
                    }
                    cx.quit();
                }
                // Tek kuyruk: işler geldiği sırayla arka iş parçacığında yürür; sonuç kaydırmayı değiştirmez.
                Etki::Arka(is) => {
                    let tx = self.arka.get_or_insert_with(|| {
                        let (tx, mut rx) = futures::channel::mpsc::unbounded();
                        cx.spawn(async move |bu, cx| {
                            while let Some(is) = rx.next().await {
                                let m = cx.background_spawn(async move { crate::yurut(is) }).await;
                                if m == M::Disk(Ok(())) {
                                    continue;
                                }
                                let r = bu.update(cx, |d, cx| {
                                    let e = d.u.guncelle(m);
                                    d.uygula(e, cx);
                                    cx.notify();
                                });
                                if r.is_err() {
                                    break;
                                }
                            }
                        })
                        .detach();
                        tx
                    });
                    let _ = tx.unbounded_send(is);
                }
                Etki::Bildir(baslik, metin) => {
                    if !crate::bildirim::gonder(&baslik, &metin) {
                        sistem::ilet(Komut::Bildirim(metin, Err("bildirim gösterilemedi".into())));
                    }
                }
                Etki::Modeller(s, anahtarli) => {
                    cx.spawn(async move |bu, cx| {
                        let r = cx
                            .background_spawn(async move {
                                let k = if anahtarli { zeka::anahtar(s)? } else { None };
                                zeka::modeller(s, k.as_deref())
                            })
                            .await;
                        let _ = bu.update(cx, |d, cx| d.gonder(M::Ayar(Ayar::Modeller(s, r)), cx));
                    })
                    .detach();
                }
                Etki::Ai { saglayici, model, sistem, soru, kol } => {
                    let (tx, mut rx) = futures::channel::mpsc::unbounded();
                    std::thread::spawn(move || {
                        let t = tx.clone();
                        let r = zeka::sohbet(saglayici, &model, &sistem, &soru, &kol, |p| {
                            let _ = t.unbounded_send(Ai::Parca(p.to_owned()));
                        });
                        let _ = tx.unbounded_send(Ai::Bitti(r));
                    });
                    self.ai = Some(cx.spawn(async move |bu, cx| {
                        while let Some(mut a) = rx.next().await {
                            // Kuyrukta birikmiş parçalar tek güncellemede işlenir.
                            let mut son = None;
                            while let Ok(b) = rx.try_recv() {
                                match (&mut a, b) {
                                    (Ai::Parca(p), Ai::Parca(q)) => p.push_str(&q),
                                    (_, b) => {
                                        son = Some(b);
                                        break;
                                    }
                                }
                            }
                            let r = bu.update(cx, |d, cx| {
                                d.gonder(M::Ai(a), cx);
                                if let Some(b) = son {
                                    d.gonder(M::Ai(b), cx);
                                }
                            });
                            if r.is_err() {
                                break;
                            }
                        }
                    }));
                }
                Etki::Iptal(kol) => {
                    zeka::iptal(&kol);
                    self.ai = None;
                }
                Etki::Dogrula(id, no) => {
                    let neden = match no {
                        crate::YEDEK => "Gizli içerik taşıyan yedeği yazmak için kimliğini doğrula",
                        crate::TASLAK => "Kilitlenen gizli taslağı açmak için kimliğini doğrula",
                        _ => "Gizli değeri göstermek için kimliğini doğrula",
                    };
                    let sonuc = sistem::dogrula(neden);
                    cx.spawn(async move |bu, cx| {
                        let ok = sonuc.await.unwrap_or(false);
                        let _ = bu.update(cx, |d, cx| d.gonder(M::Dogrulandi(id, no, ok), cx));
                    })
                    .detach();
                }
                Etki::PanoOku => {
                    let t = sistem::pano_markdown().or_else(|| cx.read_from_clipboard().and_then(|p| p.text()));
                    self.gonder(M::Pano(t), cx);
                }
                Etki::Menu(satirlar) => {
                    if let Some(m) = &self.menu {
                        m.guncelle(&satirlar);
                    }
                }
                Etki::Zil(None) => self.zil = None,
                Etki::Zil(Some(an)) => {
                    let kalan = (an - jiff::Timestamp::now().as_millisecond()).max(0).unsigned_abs();
                    self.zil = Some(cx.spawn(async move |bu, cx| {
                        cx.background_executor().timer(Duration::from_millis(kalan)).await;
                        let _ = bu.update(cx, |d, cx| d.gonder(M::Zil, cx));
                    }));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Renkler

/// macOS sistem renkleri; zemin hafif saydamdır, pencere arkasındaki bulanıklık görünür.
#[derive(Clone, Copy)]
struct R {
    zemin: Hsla,
    kart: Hsla,
    balon: Hsla,
    balon_kenar: Hsla,
    kenar: Hsla,
    bolum: Hsla,
    sekme: Hsla,
    mavi: Hsla,
    yesil: Hsla,
    soluk: Hsla,
    kod: Hsla,
    uyari: Hsla,
    uyari_yazi: Hsla,
    yazi: Hsla,
    vurgu: Hsla,
    golge: Hsla,
}

fn rgb8(r: u8, g: u8, b: u8, a: f32) -> Hsla {
    let c = Rgba { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a };
    c.into()
}

fn renk(koyu: bool) -> R {
    if koyu {
        R {
            zemin: rgb8(28, 28, 30, 0.80),
            kart: rgb8(44, 44, 46, 0.94),
            balon: rgb8(10, 132, 255, 0.22),
            balon_kenar: rgb8(10, 132, 255, 0.35),
            kenar: rgb8(255, 255, 255, 0.10),
            bolum: rgb8(118, 118, 128, 0.24),
            sekme: rgb8(99, 99, 102, 0.85),
            mavi: rgb8(10, 132, 255, 1.0),
            yesil: rgb8(48, 209, 88, 1.0),
            soluk: rgb8(152, 152, 159, 1.0),
            kod: rgb8(0, 0, 0, 0.28),
            uyari: rgb8(255, 214, 10, 0.14),
            uyari_yazi: rgb8(255, 214, 120, 1.0),
            yazi: rgb8(242, 242, 247, 1.0),
            vurgu: rgb8(255, 196, 0, 0.30),
            golge: rgb8(0, 0, 0, 0.40),
        }
    } else {
        R {
            zemin: rgb8(246, 246, 248, 0.80),
            kart: rgb8(255, 255, 255, 0.95),
            balon: rgb8(0, 122, 255, 0.13),
            balon_kenar: rgb8(0, 122, 255, 0.22),
            kenar: rgb8(0, 0, 0, 0.09),
            bolum: rgb8(118, 118, 128, 0.14),
            sekme: rgb8(255, 255, 255, 1.0),
            mavi: rgb8(0, 122, 255, 1.0),
            yesil: rgb8(52, 199, 89, 1.0),
            soluk: rgb8(120, 120, 128, 1.0),
            kod: rgb8(0, 0, 0, 0.045),
            uyari: rgb8(255, 204, 0, 0.22),
            uyari_yazi: rgb8(120, 90, 10, 1.0),
            yazi: rgb8(29, 29, 31, 1.0),
            vurgu: rgb8(255, 200, 0, 0.40),
            golge: rgb8(0, 0, 0, 0.12),
        }
    }
}

fn golge(r: &R, buyuk: bool) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: r.golge,
        offset: point(px(0.), px(if buyuk { 6. } else { 2. })),
        blur_radius: px(if buyuk { 20. } else { 8. }),
        spread_radius: px(0.),
        inset: false,
    }]
}

// ---------------------------------------------------------------- Pencere

/// Bir pencerenin içeriği; durum paylaşılan `Durum`dadır.
pub struct Pencere {
    durum: Entity<Durum>,
    serit: bool,
    giris: Entity<TextareaState>,
    anahtar: Entity<InputState>,
    suzgec: Entity<InputState>,
    kaydir: ScrollHandle,
    zaman_kaydir: UniformListScrollHandle,
    odak: FocusHandle,
    _abonelikler: Vec<Subscription>,
}

/// Yeni bir pencere açar; `serit` hep üstte duran ince şerittir. Pencere açılınca çözülen görev döner.
pub fn pencere_ac(durum: Entity<Durum>, serit: bool, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<Pencere>)>> {
    let (w, h) = if serit { (620., 104.) } else { (900., 640.) };
    let sinir = Bounds::centered(None, size(px(w), px(h)), cx);
    let secenek = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(sinir)),
        titlebar: Some(TitlebarOptions {
            title: Some("Not Sohbeti".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        window_background: WindowBackgroundAppearance::Blurred,
        window_min_size: Some(size(px(360.), px(90.))),
        kind: if serit { WindowKind::PopUp } else { WindowKind::Normal },
        ..Default::default()
    };
    gpui_kit::open_window(secenek, cx, move |window, cx| cx.new(|cx| Pencere::yeni(durum, serit, window, cx)))
}

/// Uygulamayı kurar: tema, kısayollar, menü, durum ve ilk pencere.
pub fn kur(cx: &mut App, dizin: PathBuf, disa: Option<PathBuf>) {
    hazirla(cx);
    let mut u = U::yeni(&dizin);
    if let Some(d) = disa {
        u.disa = d;
    }
    let durum = cx.new(|cx| {
        let mut d = Durum::yeni(u);
        d.basla(cx);
        d
    });
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    let kisayol = sistem::kisayol_kur(tx.clone());
    let menu = sistem::MenuCubugu::kur(tx);
    durum.update(cx, |d, cx| {
        d._kisayol = kisayol;
        d.menu = menu;
        // Menü simgesi açılışta kurulur; ilk hatırlatma satırlarını şimdi ver.
        let e = d.u.menu_etkisi();
        d.uygula(e, cx);
    });
    pencere_ac(durum.clone(), false, cx).detach_and_log_err(cx);
    cx.set_global(AnaDurum(durum.clone()));
    cx.spawn(async move |cx| {
        while let Some(k) = rx.next().await {
            cx.update(|cx| match k {
                Komut::Ac => one_getir(&durum, cx),
                Komut::Cik => durum.update(cx, |d, cx| d.gonder(M::Kapat, cx)),
                // Gösterilemeyen bildirim uygulamada okunana kadar durur; pencere öne gelir.
                Komut::Bildirim(metin, r) => {
                    if r.is_err() {
                        one_getir(&durum, cx);
                    }
                    durum.update(cx, |d, cx| d.gonder(M::Bildirildi(metin, r), cx));
                }
            });
        }
    })
    .detach();
}

struct AnaDurum(Entity<Durum>);
impl Global for AnaDurum {}

/// Dock simgesine tıklanınca (`Application::on_reopen`): pencere kapalıysa yeniden açılır.
pub fn yeniden_ac(cx: &mut App) {
    if let Some(d) = cx.try_global::<AnaDurum>().map(|g| g.0.clone()) {
        one_getir(&d, cx);
    }
}

/// Pencereyi öne getirir (yoksa yenisini açar) ve yazma satırına odaklar.
fn one_getir(durum: &Entity<Durum>, cx: &mut App) {
    cx.activate(true);
    match cx.windows().into_iter().next() {
        Some(w) => {
            let _ = w.update(cx, |_, window, _| window.activate_window());
            durum.update(cx, |_, cx| cx.emit(Olay::Odak));
        }
        None => {
            let serit = durum.read(cx).u.serit_mi();
            pencere_ac(durum.clone(), serit, cx).detach_and_log_err(cx);
        }
    }
}

/// Tema (imleç yanıp sönmez), kısayollar, menü ve son pencere kapanınca çıkış.
pub fn hazirla(cx: &mut App) {
    Theme::update(cx, |t| t.cursor_blink = gpui_kit::base::input::CursorBlink::steady());
    let mut tuslar = vec![
        KeyBinding::new("cmd-j", SeritAc, None),
        KeyBinding::new("cmd-,", AyarAc, None),
        KeyBinding::new("cmd-q", Cikis, None),
        KeyBinding::new("escape", KacTusu, None),
    ];
    let sekme = ["cmd-0", "cmd-1", "cmd-2", "cmd-3", "cmd-4", "cmd-5", "cmd-6", "cmd-7", "cmd-8", "cmd-9"];
    tuslar.extend(sekme.into_iter().enumerate().map(|(i, t)| KeyBinding::new(t, Sekme(i), None)));
    cx.bind_keys(tuslar);
    cx.set_menus(vec![Menu {
        name: "Not Sohbeti".into(),
        items: vec![
            MenuItem::action("Ayarlar…", AyarAc),
            MenuItem::action("Şerit Aç/Kapa", SeritAc),
            MenuItem::separator(),
            MenuItem::action("Not Sohbeti'nden Çık", Cikis),
        ],
        disabled: false,
    }]);
}

impl Pencere {
    fn yeni(durum: Entity<Durum>, serit: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let taslak = durum.read(cx).u.taslak().to_owned();
        let giris = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
                .placeholder("Not yaz ve Enter'a bas…");
            if !taslak.is_empty() {
                s.set_value(taslak.clone(), window, cx);
            }
            s
        });
        let anahtar = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Anahtarı yapıştır"));
        let suzgec = cx.new(|cx| InputState::new(window, cx).placeholder("Model ara"));
        let mut ab = Vec::new();
        ab.push(cx.observe(&durum, |bu, d, cx| {
            let alta = d.read(cx).alta;
            let (o, m) = (bu.kaydir.offset(), bu.kaydir.max_offset());
            if alta || o.y <= -m.y + px(4.) {
                bu.kaydir.scroll_to_bottom();
            }
            if alta {
                bu.zaman_kaydir.scroll_to_bottom();
            }
            cx.notify();
        }));
        ab.push(cx.subscribe_in(&durum, window, |bu, _, o: &Olay, window, cx| match o {
            Olay::Taslak(s) => bu.taslak_yaz(s, window, cx),
            Olay::Odak => bu.odaklan(window, cx),
            Olay::Palet => {
                bu.odaklan(window, cx);
                window.show_character_palette();
            }
            Olay::Serit(b) if *b != bu.serit => bu.serit_gec(*b, window, cx),
            Olay::Serit(_) => {}
            Olay::AnahtarTemizle => bu.anahtar.update(cx, |a, cx| a.set_value("", window, cx)),
        }));
        ab.push(cx.subscribe_in(&giris, window, |bu, g, o: &InputEvent, _, cx| match o {
            InputEvent::Change => {
                let s = g.read(cx).value().to_string();
                bu.gonder(M::Yaz(s), cx);
            }
            InputEvent::PressEnter { secondary: false, shift: false } => bu.durum.update(cx, |d, cx| {
                d.tus(Tus::Enter, cx);
            }),
            _ => {}
        }));
        ab.push(cx.subscribe_in(&anahtar, window, |bu, a, o: &InputEvent, _, cx| match o {
            InputEvent::Change => {
                let s = a.read(cx).value().to_string();
                bu.gonder(M::Ayar(Ayar::Anahtar(s)), cx);
            }
            InputEvent::PressEnter { .. } => bu.anahtar_kaydet(cx),
            _ => {}
        }));
        ab.push(cx.subscribe_in(&suzgec, window, |bu, a, o: &InputEvent, _, cx| {
            if matches!(o, InputEvent::Change) {
                let s = a.read(cx).value().to_string();
                bu.gonder(M::Ayar(Ayar::Suzgec(s)), cx);
            }
        }));
        let d2 = durum.clone();
        window.on_window_should_close(cx, move |_, cx| {
            d2.update(cx, |d, cx| d.gonder(M::PencereKapandi, cx));
            true
        });
        let d3 = durum.clone();
        ab.push(window.observe_window_appearance(move |window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            let koyu = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
            d3.update(cx, |d, cx| d.gonder(M::Tema(koyu), cx));
        }));
        Theme::sync_system_appearance(Some(window), cx);
        let koyu = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        durum.update(cx, |d, cx| d.gonder(M::Tema(koyu), cx));
        let bu = Self {
            durum,
            serit,
            giris,
            anahtar,
            suzgec,
            kaydir: ScrollHandle::new(),
            zaman_kaydir: UniformListScrollHandle::new(),
            odak: cx.focus_handle(),
            _abonelikler: ab,
        };
        bu.giris.update(cx, |s, cx| s.focus(window, cx));
        bu
    }

    fn gonder(&self, m: M, cx: &mut Context<Self>) {
        self.durum.update(cx, |d, cx| d.gonder(m, cx));
    }

    fn taslak_yaz(&mut self, s: &str, window: &mut Window, cx: &mut Context<Self>) {
        let s = s.to_owned();
        self.giris.update(cx, |g, cx| {
            if g.value().as_ref() != s {
                g.set_value(s.clone(), window, cx);
                g.set_selected_range(s.len()..s.len(), cx);
            }
        });
    }

    fn odaklan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.durum.read(cx).u.ayar_acik() {
            window.focus(&self.odak, cx);
        } else {
            self.giris.update(cx, |g, cx| g.focus(window, cx));
        }
    }

    fn anahtar_kaydet(&mut self, cx: &mut Context<Self>) {
        self.gonder(M::Ayar(Ayar::AnahtarKaydet), cx);
    }

    /// Şerit kipine geçerken pencere değişir: yenisi açılır, açılınca eskisi kapanır.
    fn serit_gec(&mut self, serit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let acilis = pencere_ac(self.durum.clone(), serit, cx);
        cx.spawn_in(window, async move |bu, cx| {
            if acilis.await.is_ok() {
                let _ = bu.update_in(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
    }

    /// Öneri kutusu açıkken ok tuşları, Tab ve Esc yazma kutusunun değil kutunun komutudur.
    fn tus(&mut self, t: Tus, cx: &mut Context<Self>) {
        if self.durum.update(cx, |d, cx| d.tus(t, cx)) {
            cx.stop_propagation();
        }
    }

    /// Üstteki balonun seçme tıklamasına geçmeden yalnız `m` gider.
    fn tik_dur(&self, m: M) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let d = self.durum.clone();
        move |_, _, cx| {
            cx.stop_propagation();
            let m = m.clone();
            d.update(cx, |d, cx| d.gonder(m, cx));
        }
    }

    fn tik(&self, m: M) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let d = self.durum.clone();
        move |_, _, cx| {
            let m = m.clone();
            d.update(cx, |d, cx| d.gonder(m, cx));
        }
    }
}

// ---------------------------------------------------------------- Küçük yapı taşları

fn metin(s: impl Into<SharedString>, boyut: f32, renk: Hsla) -> Div {
    div().text_size(px(boyut)).text_color(renk).child(s.into())
}

fn hap(r: &R, icerik: impl IntoElement, uyari: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(r.kenar)
        .bg(if uyari { r.uyari } else { r.bolum })
        .when(uyari, |d| d.text_color(r.uyari_yazi))
        .child(icerik)
}

fn sayi_hapi(r: &R, s: impl Into<SharedString>) -> Div {
    div().px_1p5().rounded_full().bg(r.soluk.opacity(0.18)).text_color(r.soluk).text_size(px(10.)).child(s.into())
}

/// Kutusuz madde satırı: `imi` nokta ya da numara; iç içe maddeler `girinti` kadar içeriden başlar.
fn madde_satiri(r: &R, girinti: usize, imi: String, metin: &Vurgulu) -> AnyElement {
    div()
        .flex()
        .gap_2()
        .pl(px(16. * girinti as f32))
        .child(div().min_w(px(14.)).flex_none().text_size(px(14.)).text_color(r.soluk).child(imi))
        .child(div().text_size(px(14.)).flex_1().min_w_0().child(vurgulu(r, metin, false)))
        .into_any_element()
}

fn kutu_serit(r: &R) -> Div {
    div().flex().items_center().gap_2().px_3().py_1p5().rounded_lg().bg(r.bolum)
}

fn vurgulu(r: &R, v: &Vurgulu, cizik: bool) -> StyledText {
    let taban = if cizik {
        HighlightStyle {
            color: Some(r.soluk),
            strikethrough: Some(StrikethroughStyle { thickness: px(1.), color: None }),
            ..Default::default()
        }
    } else {
        HighlightStyle::default()
    };
    let gecerli = |a: &&std::ops::Range<usize>| a.start < a.end && a.end <= v.metin.len();
    // Vurgu ve kalın aralıkları kesişebilir: sınırlardan parçalara bölünür, her parça kendi biçimini taşır.
    let mut sinir: Vec<usize> = [0, v.metin.len()].into();
    sinir.extend(v.vurgu.iter().chain(&v.kalin).filter(gecerli).flat_map(|a| [a.start, a.end]));
    sinir.sort_unstable();
    sinir.dedup();
    let icinde = |l: &[std::ops::Range<usize>], a: usize| l.iter().filter(gecerli).any(|x| x.start <= a && a < x.end);
    let parcalar: Vec<(std::ops::Range<usize>, HighlightStyle)> = sinir
        .windows(2)
        .filter_map(|w| {
            let mut st = if cizik { taban } else { HighlightStyle::default() };
            if icinde(&v.vurgu, w[0]) {
                st.background_color = Some(r.vurgu);
            }
            if icinde(&v.kalin, w[0]) {
                st.font_weight = Some(FontWeight::BOLD);
            }
            (st != HighlightStyle::default()).then_some((w[0]..w[1], st))
        })
        .collect();
    StyledText::new(v.metin.clone()).with_highlights(parcalar)
}

impl Pencere {
    fn dugme(&self, r: &R, id: impl Into<ElementId>, etiket: &str, m: M) -> impl IntoElement {
        let (kart, bolum, kenar) = (r.kart, r.bolum, r.kenar);
        div()
            .id(id)
            .px_2()
            .py_0p5()
            .rounded_md()
            .border_1()
            .border_color(kenar)
            .bg(kart)
            .text_size(px(11.))
            .cursor_pointer()
            .hover(move |s| s.bg(bolum))
            .child(etiket.to_owned())
            .on_click(self.tik_dur(m))
    }

    fn birincil(&self, r: &R, id: impl Into<ElementId>, etiket: &str, m: M, ana: bool) -> impl IntoElement {
        let (mavi, bolum, kenar, yazi) = (r.mavi, r.bolum, r.kenar, r.yazi);
        div()
            .id(id)
            .px_3p5()
            .py_1()
            .rounded_lg()
            .text_size(px(13.))
            .cursor_pointer()
            .when(ana, |d| d.bg(mavi).text_color(gpui_kit::white()).hover(|s| s.opacity(0.85)))
            .when(!ana, |d| d.bg(bolum).border_1().border_color(kenar).text_color(yazi).hover(|s| s.opacity(0.8)))
            .child(etiket.to_owned())
            .on_click(self.tik(m))
    }

    fn yuvarlak(&self, r: &R, id: impl Into<ElementId>, isaretli: bool, m: Option<M>) -> impl IntoElement {
        let (mavi, soluk) = (r.mavi, r.soluk);
        div()
            .id(id)
            .size(px(16.))
            .flex_none()
            .rounded_full()
            .border_2()
            .border_color(if isaretli { mavi } else { soluk })
            .bg(if isaretli { mavi } else { gpui_kit::transparent_black() })
            .flex()
            .items_center()
            .justify_center()
            .when(m.is_some(), |d| d.cursor_pointer())
            .when(isaretli, |d| d.child(div().text_size(px(10.)).text_color(gpui_kit::white()).child("✓")))
            .when_some(m, |d, m| d.on_click(self.tik_dur(m)))
    }

    // ------------------------------------------------------------ Not akışı

    fn balon(&self, r: &R, b: &Balon) -> impl IntoElement {
        let id = b.id;
        let mut govde = div().flex().flex_col().gap_0p5();
        for (k, s) in b.govde.iter().enumerate() {
            let e: AnyElement = match s {
                Satir::Baslik(v) => div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(vurgulu(r, v, false))
                    .into_any_element(),
                Satir::Duz(v) => div().text_size(px(14.)).child(vurgulu(r, v, false)).into_any_element(),
                Satir::Bolum { seviye, metin } => div()
                    .text_size(px(match seviye {
                        1 => 17.,
                        2 => 15.5,
                        _ => 14.5,
                    }))
                    .font_weight(if *seviye == 1 { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                    .child(vurgulu(r, metin, false))
                    .into_any_element(),
                Satir::Imli { girinti, metin } => madde_satiri(r, *girinti, "•".into(), metin),
                Satir::Numarali { girinti, no, metin } => madde_satiri(r, *girinti, format!("{no}."), metin),
                Satir::Alinti(v) => div()
                    .border_l_2()
                    .border_color(r.soluk.opacity(0.5))
                    .pl_2p5()
                    .text_size(px(14.))
                    .text_color(r.soluk)
                    .child(vurgulu(r, v, false))
                    .into_any_element(),
                Satir::Tablo(satirlar) => div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(r.kenar)
                    .rounded_md()
                    .overflow_hidden()
                    .children(satirlar.iter().enumerate().map(|(i, s)| {
                        div()
                            .flex()
                            .when(i > 0, |d| d.border_t_1().border_color(r.kenar))
                            .when(i == 0, |d| d.bg(r.bolum).font_weight(FontWeight::SEMIBOLD))
                            .children(s.iter().enumerate().map(|(j, h)| {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_2()
                                    .py_0p5()
                                    .text_size(px(12.))
                                    .when(j > 0, |d| d.border_l_1().border_color(r.kenar))
                                    .child(vurgulu(r, h, false))
                            }))
                    }))
                    .into_any_element(),
                Satir::Madde { yapildi, metin, no } => div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.yuvarlak(r, ("md", k), *yapildi, Some(M::Isaret(id, *no))))
                    .child(div().text_size(px(14.)).flex_1().min_w_0().child(vurgulu(r, metin, *yapildi)))
                    .into_any_element(),
                Satir::Kod(kod) => kutu(r)
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .child(div().flex().justify_end().child(self.dugme(r, ("kk", k), "Kopyala", M::Kopya(kod.clone()))))
                    .child(div().font_family("Menlo").text_size(px(12.)).child(kod.clone()))
                    .into_any_element(),
                Satir::Baglanti(u) => satir_kutusu(r)
                    .child(div().text_size(px(12.)).child("🔗"))
                    .child(
                        div()
                            .id(("bg", k))
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(r.mavi)
                            .cursor_pointer()
                            .child(u.clone())
                            .on_click(self.tik(M::Ac(u.clone()))),
                    )
                    .child(self.dugme(r, ("bk", k), "Kopyala", M::Kopya(u.clone())))
                    .into_any_element(),
                Satir::Gizli { etiket, gosterilen, ham, acik, no } => satir_kutusu(r)
                    .when(!etiket.is_empty(), |d| d.child(metin_soluk(r, format!("{etiket}:"), 12.)))
                    .child(div().flex_1().min_w_0().font_family("Menlo").text_size(px(12.)).child(gosterilen.clone()))
                    .child(self.dugme(r, ("gs", *no), if *acik { "Gizle" } else { "Göster" }, M::Goster(id, *no)))
                    .when(*acik, |d| d.child(self.dugme(r, ("gk", *no), "Kopyala", M::Kopya(ham.clone()))))
                    .into_any_element(),
            };
            govde = govde.child(e);
        }
        let mut alt = div().flex().items_center().justify_end().gap_1p5();
        let devami = match b.katla {
            Katlama::Yok => None,
            Katlama::Katli(_) => Some("devamı"),
            Katlama::Acik => Some("daralt"),
        };
        if let Some(e) = devami {
            let soluk = r.soluk;
            alt = alt
                .child(
                    div()
                        .id(("devami", id as usize))
                        .text_size(px(11.))
                        .text_color(soluk)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.7))
                        .child(e)
                        .on_click(self.tik_dur(M::Devami(id))),
                )
                .child(div().flex_1());
        }
        if let Some(s) = &b.sayac {
            alt = alt.child(metin_soluk(r, s.clone(), 11.));
        }
        if let Some(k) = &b.kat {
            alt = alt.child(metin_soluk(r, k.clone(), 11.));
        }
        if let Some(h) = &b.zil {
            alt = alt.child(hap(r, div().text_size(px(11.)).child(format!("🔔 {h} hatırlatma")), true).py_0().px_2());
        }
        if b.sabit {
            alt = alt.child(div().text_size(px(10.)).child("📌"));
        }
        alt = alt.child(metin_soluk(r, b.saat.clone(), 11.));
        let kart = b.genis;
        // Biçimli ya da uzun not pencereye yayılır; kısa liste ve kod sabit genişlikte kalır (katlama genişliği oynatmaz).
        let yayil = kart && b.yayil;
        div()
            .id(("balon", id as usize))
            .flex()
            .flex_col()
            .gap_0p5()
            .px_2p5()
            .py_1p5()
            .rounded_2xl()
            .min_w_0()
            // Kısa düz not içerik kadar kalır, tavanı pencereyle orantılıdır; biçimli not kapsayıcının %85'ine yayılır
            // (pencere daralınca daralır, tablo sütunları genişliği paylaşır, hücre metni sarılır).
            .max_w(relative(0.85))
            .when(yayil, |d| d.w(relative(0.85)))
            .when(kart && !yayil, |d| d.w(px(420.)))
            .bg(if kart { r.kart } else { r.balon })
            .border(if b.secili { px(2.) } else { px(1.) })
            .border_color(if b.secili {
                r.mavi
            } else if kart {
                r.kenar
            } else {
                r.balon_kenar
            })
            .when(kart, |d| d.shadow(golge(r, false)))
            .cursor_pointer()
            .on_click(self.tik(M::Sec(id)))
            .child(govde)
            .child(alt)
    }

    fn ai_karti(&self, r: &R, k: &AiKarti) -> impl IntoElement {
        let mut ust =
            div().flex().items_center().gap_2().child(metin_soluk(r, k.baslik.clone(), 12.)).child(div().flex_1());
        if let Some(s) = &k.sag {
            ust = ust.child(metin_soluk(r, s.clone(), 12.));
        }
        if let Some(ozet) = k.sekme {
            let sek = |ad: &'static str, on: bool, m: bool| {
                let (sekme, soluk) = (r.sekme, r.soluk);
                div()
                    .id(ad)
                    .px_2p5()
                    .py_0p5()
                    .rounded_md()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(on, move |d| d.bg(sekme))
                    .when(!on, move |d| d.text_color(soluk))
                    .child(ad)
                    .on_click(self.tik(M::AiSekme(m)))
            };
            ust = ust.child(
                div().flex().p_0p5().rounded_lg().bg(r.bolum).child(sek("Düzeltilmiş", !ozet, false)).child(sek(
                    "Kısa özet",
                    ozet,
                    true,
                )),
            );
        }
        let mut c = div().flex().flex_col().gap_2p5().child(ust);
        match &k.govde {
            AiGovde::Hata(h) => c = c.child(metin(format!("Olmadı: {h}"), 13., rgb8(255, 69, 58, 1.0))),
            AiGovde::Dusunuyor(m) => c = c.child(metin_soluk(r, m.clone(), 13.)),
            AiGovde::Metin(m) => c = c.child(metin(m.clone(), 14., r.yazi)),
            AiGovde::Liste(l) => {
                for (i, x) in l.iter().enumerate() {
                    c = c.child(match x {
                        ListeOgesi::Baslik(m) => div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(m.clone())
                            .into_any_element(),
                        ListeOgesi::Madde(m) => div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.yuvarlak(r, ("ai-md", i), false, None))
                            .child(div().text_size(px(14.)).child(m.clone()))
                            .into_any_element(),
                    });
                }
            }
        }
        if !k.kaynaklar.is_empty() {
            c = c.child(metin_soluk(r, "Kaynaklar", 11.));
            let mut hapler = div().flex().flex_wrap().gap_1p5();
            for (id, e) in &k.kaynaklar {
                hapler = hapler.child(
                    hap(r, div().text_size(px(11.)).child(e.clone()), false)
                        .id(("kaynak", *id as usize))
                        .py_0p5()
                        .cursor_pointer()
                        .on_click(self.tik(M::Git(*id))),
                );
            }
            c = c.child(hapler);
        }
        let mut alt = div().flex().items_center().gap_2();
        for (i, d) in k.dugmeler.iter().enumerate() {
            alt = alt.child(self.birincil(r, ("ai-d", i), &d.etiket, d.m.clone(), d.birincil));
        }
        alt = alt.child(div().flex_1()).child(metin_soluk(r, k.ipucu.clone(), 11.));
        let kart = div()
            .flex()
            .flex_col()
            .gap_2p5()
            .px_4()
            .py_3()
            .rounded_2xl()
            .w(px(if k.sola { 520. } else { 440. }))
            .max_w_full()
            .bg(r.kart)
            .border_1()
            .border_color(r.kenar)
            .shadow(golge(r, true))
            .child(c)
            .child(alt);
        div().w_full().flex().when(!k.sola, |d| d.justify_end()).child(kart)
    }

    fn oneri_kutusu(&self, r: &R, k: &OneriKutusu) -> impl IntoElement {
        let mut c = div().flex().flex_col().gap_0p5().child(metin_soluk(r, k.baslik.clone(), 11.));
        for (i, o) in k.ogeler.iter().enumerate() {
            let mavi = r.mavi;
            c = c.child(
                div()
                    .id(("oneri", i))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(o.on, move |d| d.bg(mavi.opacity(0.16)))
                    .child(
                        div()
                            .when(k.kip == ':', |d| d.w(px(120.)).font_family("Menlo"))
                            .when(k.kip != ':', |d| d.font_weight(FontWeight::SEMIBOLD))
                            .flex_none()
                            .text_size(px(13.))
                            .child(o.ad.clone()),
                    )
                    .child(div().flex_1().min_w_0().text_size(px(12.)).text_color(r.soluk).child(o.aciklama.clone()))
                    .when(o.on, |d| d.child(metin_soluk(r, "↵", 12.)))
                    .on_click(self.tik(M::OneriSec(k.bas + i))),
            );
        }
        c = c.child(metin_soluk(r, k.ipucu.clone(), 11.));
        div()
            .p_2()
            .w(px(470.))
            .max_w_full()
            .rounded_xl()
            .bg(r.kart)
            .border_1()
            .border_color(r.kenar)
            .shadow(golge(r, true))
            .child(c)
    }

    /// Yazma satırı ve üstündeki ileti.
    fn alt(&self, r: &R, a: &Alt) -> impl IntoElement {
        let mut c = div().flex().flex_col().gap_1p5();
        if let Some((hata, m)) = &a.mesaj {
            c = c.child(metin(m.clone(), 12., if *hata { rgb8(255, 69, 58, 1.0) } else { r.soluk }));
        }
        let sag: AnyElement = match &a.sag {
            SagIpucu::Kilavuz(k) => {
                div().text_size(px(11.)).text_color(r.soluk).font_family("Menlo").child(k.clone()).into_any_element()
            }
            SagIpucu::Sayi { sayi, ek } => div()
                .flex()
                .items_center()
                .gap_2()
                .child(sayi_hapi(r, sayi.clone()).text_size(px(11.)))
                .when_some(ek.clone(), |d, e| d.child(metin_soluk(r, e, 11.)))
                .into_any_element(),
        };
        let kenar = if a.arama { rgb8(230, 170, 30, 1.0) } else { r.mavi.opacity(0.55) };
        c.child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .px_3()
                .rounded_xl()
                .bg(r.kart)
                .border(if a.arama { px(2.) } else { px(1.5) })
                .border_color(kenar)
                .shadow(vec![BoxShadow {
                    color: kenar.opacity(0.25),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(6.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .py_1()
                        .text_size(px(15.))
                        .child(Textarea::new(&self.giris).appearance(false).bordered(false).on_paste({
                            let giris = self.giris.clone();
                            // Panoda biçimli HTML varsa Markdown olarak girilir (seçimin yerine); yoksa düz yapıştırma.
                            move |_, window, cx| {
                                let Some(md) = sistem::pano_markdown() else { return false };
                                giris.update(cx, |g, cx| g.replace(md, window, cx));
                                true
                            }
                        })),
                )
                .child(sag),
        )
    }

    fn ana(&self, r: &R, a: &Ana) -> AnyElement {
        // Üst çubuk: segmentli kategori sekmeleri, sağda yapay zekâ rozeti ve not sayısı.
        let mut sekmeler = div().flex().items_center().gap_0p5().p_0p5().rounded_lg().bg(r.bolum);
        for (i, s) in a.sekmeler.iter().enumerate() {
            let (sekme, yazi) = (r.sekme, r.yazi);
            let golgesi = s.secili;
            let sekme_div = div()
                .id(("sekme", i))
                .flex()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_1()
                .rounded_md()
                .text_size(px(13.))
                .cursor_pointer()
                .when(s.secili, move |d| d.bg(sekme).text_color(yazi).when(golgesi, |d| d.shadow_sm()))
                .child(s.etiket())
                .when_some(s.sayi, |d, n| d.child(sayi_hapi(r, n.to_string())))
                .on_click(self.tik(M::Sekme(s.ad.clone())));
            // Tümü dışındaki her sekmenin sağ tık menüsü (çöp sekme değildir).
            sekmeler = if i == 0 {
                sekmeler.child(sekme_div)
            } else {
                let varsayilan = s.varsayilan;
                // Varsayılan ilk sıradadır ve yerinden oynamaz: ona ve yanındakine yön ok'u kapalı.
                let var_mi = a.sekmeler.iter().any(|x| x.varsayilan);
                let ilk = i == 1 || (var_mi && i == 2);
                let son = i + 1 == a.sekmeler.len() || varsayilan;
                let (durum, ad) = (self.durum.clone(), s.ad.clone());
                sekmeler.child(sekme_div.context_menu(move |menu, _, _| {
                    let oge = |etiket: &'static str, islem: KatIslem| {
                        let (durum, ad) = (durum.clone(), ad.clone());
                        PopupMenuItem::new(etiket).on_click(move |_, window, cx| {
                            // Menü kapandıktan sonra çalışır: odak yazma satırında kalır.
                            let (durum, ad) = (durum.clone(), ad.clone());
                            window.defer(cx, move |_, cx| {
                                durum.update(cx, |d, cx| d.gonder(M::KatIslem(ad, islem), cx));
                            });
                        })
                    };
                    menu.item(oge("Yeniden adlandır", KatIslem::Ad))
                        .item(oge("Simge değiştir", KatIslem::Simge))
                        .separator()
                        .item(oge("Sola taşı", KatIslem::Sol).disabled(ilk))
                        .item(oge("Sağa taşı", KatIslem::Sag).disabled(son))
                        .separator()
                        .item(oge(
                            if varsayilan { "Varsayılanı kaldır" } else { "Varsayılan yap" },
                            KatIslem::Varsayilan,
                        ))
                        .separator()
                        .item(oge("Sil", KatIslem::Sil).danger())
                }))
            };
        }
        let mut sag = div().flex().items_center().gap_2p5().flex_none();
        if let Some(z) = &a.rozet {
            let renk = if z.yerel { r.yesil } else { r.soluk };
            sag = sag.child(
                hap(
                    r,
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().text_size(px(9.)).text_color(renk).child(if z.yerel { "●" } else { "☁" }))
                        .child(div().text_size(px(12.)).child(z.metin.clone())),
                    !z.yerel,
                )
                .id("rozet")
                .cursor_pointer()
                .on_click(self.tik(M::Ayar(Ayar::Ac))),
            );
        }
        sag = sag.child(metin_soluk(r, a.sayi.clone(), 12.));
        let ust = div()
            .flex()
            .items_center()
            .gap_3()
            .h(px(46.))
            .flex_none()
            .pl(px(84.))
            .pr_4()
            .child(div().id("sekmeler").flex_1().min_w_0().overflow_x_scroll().child(div().flex().child(sekmeler)))
            .child(sag);

        let mut govde = div().flex().flex_col().gap_2().flex_1().min_h_0().px_4().pb_3();
        if let Some(g) = &a.gizlilik {
            govde = govde.child(
                div()
                    .flex()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .bg(r.uyari)
                    .text_color(r.uyari_yazi)
                    .text_size(px(12.))
                    .child("☁")
                    .child(g.clone()),
            );
        }
        match &a.bant {
            Some(Bant::Arama { ad, sorgu, sag }) => {
                govde = govde.child(
                    kutu_serit(r)
                        .child(metin_soluk(r, ad.clone(), 12.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(sorgu.clone()))
                        .child(div().flex_1())
                        .child(metin_soluk(r, sag.clone(), 12.)),
                );
            }
            Some(Bant::Cop { baslik, ipucu }) => {
                govde = govde.child(
                    kutu_serit(r)
                        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(baslik.clone()))
                        .child(div().flex_1())
                        .child(metin_soluk(r, ipucu.clone(), 11.)),
                );
            }
            None => {}
        }
        if let Some((baslik, s)) = &a.sabitler {
            let mut c = div().flex().flex_col().gap_0p5().child(metin_soluk(r, baslik.clone(), 11.));
            for x in s {
                let bolum = r.bolum;
                c = c.child(
                    div()
                        .id(("sabit", x.id as usize))
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .px_2p5()
                        .py_1p5()
                        .rounded_lg()
                        .bg(r.kart)
                        .border_1()
                        .border_color(r.kenar)
                        .cursor_pointer()
                        .hover(move |s| s.bg(bolum))
                        .child(div().text_size(px(11.)).child("📌"))
                        .child(div().flex_1().min_w_0().text_size(px(13.)).child(x.metin.clone()))
                        .child(metin_soluk(r, format!("#{}", x.kat), 11.))
                        .on_click(self.tik(M::Git(x.id))),
                );
            }
            govde = govde.child(c);
        }
        // Akış
        let mut akis = div().flex().flex_col().gap_1().py_1();
        for o in &a.ogeler {
            akis = match o {
                Oge::DahaEski(m) => akis.child(
                    div()
                        .id("daha-eski")
                        .flex()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(r.mavi)
                        .cursor_pointer()
                        .child(m.clone())
                        .on_click(self.tik(M::DahaEski)),
                ),
                Oge::Gun(g) => akis.child(div().flex().justify_center().py_0p5().child(
                    div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(r.soluk).child(g.clone()),
                )),
                Oge::Not { balon, ip } => {
                    let mut s =
                        div().flex().flex_col().gap_0p5().child(div().flex().justify_end().child(self.balon(r, balon)));
                    if let Some(ip) = ip {
                        s = s.child(
                            div()
                                .flex()
                                .justify_end()
                                .font_family("Menlo")
                                .text_size(px(11.))
                                .text_color(r.soluk)
                                .child(ip.clone()),
                        );
                    }
                    akis.child(s)
                }
            };
        }
        if let Some(o) = &a.oneri_seridi {
            let mut sat = div().flex().items_center().gap_1p5().child(metin_soluk(r, o.baslik.clone(), 11.));
            if let Some(k) = &o.kat {
                sat = sat.child(
                    hap(r, div().text_size(px(11.)).child(format!("#{k} ✓")), false)
                        .id("oneri-kat")
                        .cursor_pointer()
                        .on_click(self.tik(M::OneriUygula(true, false))),
                );
            }
            if let Some(t) = &o.zil {
                sat = sat.child(
                    hap(r, div().text_size(px(11.)).child(format!("🔔 {t} hatırlat")), true)
                        .id("oneri-zil")
                        .cursor_pointer()
                        .on_click(self.tik(M::OneriUygula(false, true))),
                );
            }
            sat = sat.child(self.dugme(r, "oneri-yok", "Yoksay", M::Kac)).child(metin_soluk(r, "Tab", 11.));
            akis = akis.child(
                div().flex().justify_end().child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded_xl()
                        .bg(r.kart)
                        .border_1()
                        .border_color(r.kenar)
                        .shadow(golge(r, false))
                        .child(sat),
                ),
            );
        }
        if let Some(k) = &a.ai {
            akis = akis.child(self.ai_karti(r, k));
        }
        let orta: AnyElement = if let Some(b) = &a.bos {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(r.soluk)
                .child(b.clone())
                .into_any_element()
        } else {
            div()
                .id("akis")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.kaydir)
                .child(akis)
                .into_any_element()
        };
        let mut orta = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(orta)
            .when_some(a.oneri_kutusu.as_ref(), |d, k| {
                d.child(div().absolute().left_0().bottom_1().child(self.oneri_kutusu(r, k)))
            });
        if !a.kacan.is_empty() {
            let mut k = div().flex().flex_col().gap_0p5().text_size(px(12.)).text_color(r.uyari_yazi);
            for (i, m) in a.kacan.iter().enumerate() {
                k = k.child(
                    div().id(("kacan", i)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(m.clone()),
                );
            }
            let tamam = self.dugme(r, "kacan-tamam", "Tamam", M::KacanOkundu);
            let bant = div().flex().items_center().gap_2().mx_3().mb_1().px_2p5().py_1p5().rounded_lg().bg(r.uyari);
            orta = orta.child(bant.child(k.flex_1().min_w_0()).child(tamam));
        }
        govde = govde.child(orta).child(self.alt(r, &a.alt));
        div().size_full().flex().flex_col().child(ust).child(govde).into_any_element()
    }

    fn serit_gorunumu(&self, r: &R, son: &str, a: &Alt) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .pt(px(30.))
            .px_2()
            .pb_2()
            .child(div().id("serit-son").text_size(px(12.)).text_color(r.soluk).overflow_hidden().child(son.to_owned()))
            .child(self.alt(r, a))
            .into_any_element()
    }

    fn zaman(&self, r: &R, z: &ZamanG) -> AnyElement {
        // Yalnız görünen satırlar çizilir: her not tek satırlık önizleme, satır yüksekliği sabit.
        let (notlar, durum, r2) = (std::rc::Rc::new(z.notlar.clone()), self.durum.clone(), *r);
        let liste = uniform_list("zaman-akis", notlar.len(), move |aralik, _, _| {
            let satir = |n: &ZamanNot| {
                let (d, id) = (durum.clone(), n.id);
                let metin = div().text_size(px(15.)).whitespace_nowrap().overflow_hidden().text_ellipsis();
                div().flex().justify_end().pb_1p5().child(
                    div()
                        .id(("zn", n.id as usize))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .p_2p5()
                        .rounded_2xl()
                        .max_w(px(560.))
                        .min_w_0()
                        .bg(r2.kart)
                        .border_1()
                        .border_color(r2.kenar)
                        .cursor_pointer()
                        .child(metin.when(n.soluk, |d| d.text_color(r2.soluk)).child(n.metin.clone()))
                        .child(div().text_size(px(11.)).text_color(r2.soluk).child(n.alt.clone()))
                        .on_click(move |_, _, cx| d.update(cx, |d, cx| d.gonder(M::Dondur(id), cx))),
                )
            };
            aralik.map(|i| satir(&notlar[i])).collect::<Vec<_>>()
        })
        .flex_1()
        .min_h_0()
        .px_3()
        .track_scroll(&self.zaman_kaydir);
        // Kaydırıcı: çubuğa tıklanan yere sarar; uzun geçmişte en çok 200 dilim.
        let (dilim, toplam) = (z.toplam.clamp(1, 200), z.toplam.max(1));
        let mut cubuk = div().flex().h(px(18.)).items_center().gap_px();
        for i in 0..=dilim {
            let adim = i * toplam / dilim;
            cubuk = cubuk.child(
                div()
                    .id(("sar", i))
                    .flex_1()
                    .h(px(if i == z.adim * dilim / toplam { 14. } else { 6. }))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if adim <= z.adim { r.mavi } else { r.soluk.opacity(0.3) })
                    .on_click(self.tik(M::Sar(adim as u32))),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .pt(px(38.))
            .px_4()
            .pb_3()
            .child(metin_soluk(r, z.baslik.clone(), 12.))
            .child(liste)
            .child(cubuk)
            .child(self.alt(r, &z.alt))
            .into_any_element()
    }

    // ------------------------------------------------------------ Ayarlar

    fn model_satiri(&self, r: &R, i: usize, m: &ModelG) -> impl IntoElement {
        let (mavi, soluk) = (r.mavi, r.soluk);
        let on = m.secili;
        div()
            .id(("model", i + m.saglayici as usize * 1000))
            .flex()
            .items_center()
            .gap_2p5()
            .px_3()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .when(on, move |d| d.bg(mavi.opacity(0.14)))
            .child(div().text_size(px(15.)).text_color(if on { mavi } else { soluk }).child(if on {
                "◉"
            } else {
                "○"
            }))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(m.ad.clone()))
            .child(metin_soluk(r, m.not.clone(), 11.))
            .on_click(self.tik(M::Ayar(Ayar::Sec(m.saglayici, m.ad.clone()))))
    }

    fn yerel_karti(&self, r: &R, y: &YerelG) -> impl IntoElement {
        let durum: AnyElement = match &y.durum {
            YerelDurum::Bakiliyor => metin_soluk(r, "Bakılıyor…", 12.).into_any_element(),
            YerelDurum::Hazir => sayi_hapi(r, "Hazır").text_size(px(11.)).into_any_element(),
            YerelDurum::Calisiyor => {
                div().text_size(px(12.)).text_color(r.yesil).child("● Çalışıyor").into_any_element()
            }
            YerelDurum::Hata(h) => div()
                .flex()
                .items_center()
                .gap_2()
                .child(metin_soluk(r, h.clone(), 12.))
                .child(self.dugme(r, ("yenile", y.saglayici as usize), "Yenile", M::Ayar(Ayar::Getir(y.saglayici))))
                .into_any_element(),
        };
        let mut k = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_xl()
            .bg(r.kart)
            .border_1()
            .border_color(r.kenar)
            .shadow(golge(r, false))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(y.ad.clone()))
                            .child(metin_soluk(r, y.adres.clone(), 11.)),
                    )
                    .child(div().flex_1())
                    .child(durum),
            );
        if let Some(m) = &y.modeller {
            if m.is_empty() {
                k = k.child(metin_soluk(r, "Yüklü model yok", 12.));
            }
            for (i, x) in m.iter().enumerate() {
                k = k.child(self.model_satiri(r, i, x));
            }
        }
        k
    }

    fn ayar(&self, r: &R, a: &AyarG) -> AnyElement {
        let (durum, durum2) = (self.durum.clone(), self.durum.clone());
        let ust = div()
            .flex()
            .items_center()
            .gap_3()
            .h(px(46.))
            .flex_none()
            .pl(px(84.))
            .pr_4()
            .child(self.dugme(r, "geri", "← Notlar", M::Ayar(Ayar::Kapat)))
            .child(div().flex_1())
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Yapay Zekâ Ayarları"))
            .child(div().flex_1())
            .child(hap(r, div().text_size(px(12.)).child(a.etkin.clone()), false))
            .child(Switch::new("oneri").checked(a.oneri).label("Kategori önerisi").on_click(move |b, _, cx| {
                let b = *b;
                durum2.update(cx, |d, cx| d.gonder(M::Ayar(Ayar::Oneri(b)), cx));
            }))
            .child(Switch::new("acik").checked(a.acik).label(if a.acik { "Açık" } else { "Kapalı" }).on_click(
                move |b, _, cx| {
                    let b = *b;
                    durum.update(cx, |d, cx| d.gonder(M::Ayar(Ayar::Acik(b)), cx));
                },
            ));
        let mut sol = div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Yerel Modeller"))
            .child(metin_soluk(r, "🛡  Çevrimdışı · Veriler Mac'te kalır", 12.));
        for y in &a.yerel {
            sol = sol.child(self.yerel_karti(r, y));
        }
        // Sağ: bulut
        let mut saglayicilar = div().flex().flex_wrap().gap_1p5();
        for s in Saglayici::BULUT {
            let on = s == a.bulut;
            let (mavi, bolum) = (r.mavi, r.bolum);
            saglayicilar = saglayicilar.child(
                div()
                    .id(("bulut", s as usize))
                    .px_2p5()
                    .py_1()
                    .rounded_lg()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(on, move |d| d.bg(mavi).text_color(gpui_kit::white()))
                    .when(!on, move |d| d.bg(bolum))
                    .child(s.ad())
                    .on_click(self.tik(M::Ayar(Ayar::Bulut(s)))),
            );
        }
        let anahtar: AnyElement = if a.anahtar_var {
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2p5()
                .py_1p5()
                .rounded_lg()
                .bg(r.kod)
                .border_1()
                .border_color(r.kenar)
                .child(div().font_family("Menlo").text_size(px(13.)).child("••••••••••••••••"))
                .child(div().text_size(px(12.)).child("🔒"))
                .child(div().flex_1())
                .child(self.dugme(r, "anahtar-sil", "Sil", M::Ayar(Ayar::AnahtarSil)))
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(Input::new(&self.anahtar)))
                .child(self.birincil(r, "anahtar-kaydet", "Kaydet", M::Ayar(Ayar::AnahtarKaydet), true))
                .into_any_element()
        };
        let getir = self.birincil(r, "getir", "Modelleri getir", M::Ayar(Ayar::Getir(a.bulut)), false);
        let mut sag = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .min_h_0()
            .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Bulut Sağlayıcılar"))
            .child(metin_soluk(r, "🔒  Kendi API anahtarın · Doğrudan bağlantı", 12.))
            .child(metin_soluk(r, "Sağlayıcı", 12.))
            .child(saglayicilar)
            .child(metin_soluk(r, "API Anahtarı", 12.))
            .child(anahtar)
            .child(metin_soluk(r, "macOS Anahtar Zinciri'nde cihaza özel saklanır", 11.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(div().when(!a.getir_aktif, |d| d.opacity(0.4)).child(getir))
                    .child(metin(
                        a.bulut_durum.clone(),
                        12.,
                        if a.bulut_hata { rgb8(255, 69, 58, 1.0) } else { r.soluk },
                    )),
            );
        if a.arama_kutusu {
            sag = sag.child(Input::new(&self.suzgec));
        }
        if !a.bulut_modeller.is_empty() {
            let mut l = div().flex().flex_col().gap_0p5();
            for (i, m) in a.bulut_modeller.iter().enumerate() {
                l = l.child(self.model_satiri(r, i, m));
            }
            sag = sag.child(
                div()
                    .id("bulut-modeller")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1()
                    .rounded_xl()
                    .bg(r.kart)
                    .border_1()
                    .border_color(r.kenar)
                    .child(l),
            );
        }
        let mut c = div().size_full().flex().flex_col().child(ust);
        if let Some(h) = &a.hata {
            c = c.child(div().px_4().pb_2().child(metin(h.clone(), 12., rgb8(255, 69, 58, 1.0))));
        }
        c.child(
            div()
                .flex()
                .gap_6()
                .flex_1()
                .min_h_0()
                .px_4()
                .child(div().id("yerel-liste").flex_1().min_w_0().overflow_y_scroll().child(sol))
                .child(div().flex_1().min_w_0().child(sag)),
        )
        .child(div().flex().justify_center().py_2().child(metin_soluk(
            r,
            "Yapay zekâ kapalıyken sıfır ağ çağrısı; uygulama bugünkü kadar hafif kalır.",
            11.,
        )))
        .into_any_element()
    }
}

/// Kod, bağlantı ve gizli satırın ortak kutusu.
fn kutu(r: &R) -> Div {
    div().flex().rounded_lg().bg(r.kod).border_1().border_color(r.kenar)
}

/// Bağlantı ve gizli satır: tek satırlık kutu.
fn satir_kutusu(r: &R) -> Div {
    kutu(r).items_center().gap_2().px_2p5().py_1p5()
}

fn metin_soluk(r: &R, s: impl Into<SharedString>, boyut: f32) -> Div {
    metin(s, boyut, r.soluk)
}

impl Render for Pencere {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ekran = self.durum.read(cx).u.gorunum();
        let r = renk(self.durum.read(cx).u.koyu_mu());
        let icerik: AnyElement = match &ekran {
            Ekran::Hata(e) => {
                div().size_full().flex().items_center().justify_center().child(e.clone()).into_any_element()
            }
            Ekran::Ayar(a) => self.ayar(&r, a),
            Ekran::Serit { son, alt } => self.serit_gorunumu(&r, son, alt),
            Ekran::Zaman(z) => self.zaman(&r, z),
            Ekran::Ana(a) => self.ana(&r, a),
        };
        div()
            .id("kok")
            .key_context("NotSohbeti")
            .track_focus(&self.odak)
            .size_full()
            .bg(r.zemin)
            .text_color(r.yazi)
            .text_size(px(14.))
            .capture_action(cx.listener(|bu, _: &MoveUp, _, cx| bu.tus(Tus::Yukari, cx)))
            .capture_action(cx.listener(|bu, _: &MoveDown, _, cx| bu.tus(Tus::Asagi, cx)))
            .capture_action(cx.listener(|bu, _: &MoveLeft, _, cx| bu.tus(Tus::Sol, cx)))
            .capture_action(cx.listener(|bu, _: &MoveRight, _, cx| bu.tus(Tus::Sag, cx)))
            .capture_action(cx.listener(|bu, _: &IndentInline, _, cx| bu.tus(Tus::Tab, cx)))
            .capture_action(cx.listener(|bu, _: &Escape, _, cx| {
                bu.gonder(M::Kac, cx);
                cx.stop_propagation();
            }))
            .on_drop(cx.listener(|bu, p: &ExternalPaths, _, cx| bu.gonder(M::Birak(p.paths().to_vec()), cx)))
            .on_action(cx.listener(|bu, _: &KacTusu, _, cx| bu.gonder(M::Kac, cx)))
            .on_action(cx.listener(|bu, _: &SeritAc, _, cx| bu.gonder(M::Serit, cx)))
            .on_action(cx.listener(|bu, _: &AyarAc, _, cx| bu.gonder(M::Ayar(Ayar::Ac), cx)))
            .on_action(cx.listener(|bu, _: &Cikis, _, cx| bu.gonder(M::Kapat, cx)))
            .on_action(cx.listener(|bu, Sekme(i): &Sekme, _, cx| {
                bu.gonder(if *i == 0 { M::Sekme(TUMU.into()) } else { M::KatNo(i - 1) }, cx);
            }))
            .child(icerik)
    }
}
