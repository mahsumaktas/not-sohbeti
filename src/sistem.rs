//! macOS'a özgü küçük parçalar: genel kısayol, menü çubuğu, Touch ID. Çekirdekten ayrıdır;
//! buradan gelen her şey `Komut` olarak ekran katmanına akar, boşta hiçbir şey yoklanmaz.

use block2::{DynBlock, RcBlock};
use futures::channel::mpsc::UnboundedSender;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, extern_class, extern_methods,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, Sel},
    sel,
};
use objc2_app_kit::{NSMenu, NSMenuItem, NSPasteboard, NSStatusBar, NSStatusItem};
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::LAPolicy;
use std::sync::{Mutex, OnceLock};

/// Sistemden uygulamaya gelen istekler.
#[derive(Debug, Clone, PartialEq)]
pub enum Komut {
    /// Pencereyi öne getir, yazma satırına odaklan.
    Ac,
    /// Uygulamadan çık.
    Cik,
    /// Bildirim ekleme sonucu: `(gövde, sonuç)`.
    Bildirim(String, Result<(), String>),
}

pub type Kanal = UnboundedSender<Komut>;

/// Genel kısayol ⌃⌥N. Tutamak yaşadıkça kısayol geçerlidir; kayıt olmazsa (başka uygulama tutuyor) `None`.
pub fn kisayol_kur(k: Kanal) -> Option<GlobalHotKeyManager> {
    let m = GlobalHotKeyManager::new().ok()?;
    let tus = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyN);
    m.register(tus).ok()?;
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.id == tus.id() && e.state == HotKeyState::Pressed {
            let _ = k.unbounded_send(Komut::Ac);
        }
    }));
    Some(m)
}

// ---------------------------------------------------------------- Menü çubuğu simgesi

static KANAL: OnceLock<Kanal> = OnceLock::new();

pub(crate) fn ilet(k: Komut) {
    if let Some(c) = KANAL.get() {
        let _ = c.unbounded_send(k);
    }
}

define_class!(
    /// Menü maddelerinin eylem hedefi: istekleri kanala iletir.
    #[unsafe(super(NSObject))]
    #[name = "NotSohbetiHedef"]
    #[thread_kind = MainThreadOnly]
    struct Hedef;

    impl Hedef {
        #[unsafe(method(ac:))]
        fn ac(&self, _gonderen: Option<&AnyObject>) {
            ilet(Komut::Ac);
        }

        #[unsafe(method(cik:))]
        fn cik(&self, _gonderen: Option<&AnyObject>) {
            ilet(Komut::Cik);
        }
    }
);

impl Hedef {
    extern_methods!(
        #[unsafe(method(new))]
        fn yeni(mtm: MainThreadMarker) -> Retained<Self>;
    );
}

define_class!(
    /// `NSMenuItem` altsınıfı: hedef ve eylemi güvenli çağrılarla koyabilmek için.
    #[unsafe(super(NSMenuItem))]
    #[name = "NotSohbetiMadde"]
    #[thread_kind = MainThreadOnly]
    struct Madde;
);

impl Madde {
    extern_methods!(
        #[unsafe(method(new))]
        fn yeni(mtm: MainThreadMarker) -> Retained<Self>;
        #[unsafe(method(setTarget:))]
        fn hedef_koy(&self, hedef: Option<&AnyObject>);
        #[unsafe(method(setAction:))]
        fn eylem_koy(&self, eylem: Option<Sel>);
    );
}

/// Menü çubuğundaki simge ve menüsü: "Aç", son hatırlatmalar, "Çık". Yaşadıkça simge durur.
pub struct MenuCubugu {
    oge: Retained<NSStatusItem>,
    hedef: Retained<Hedef>,
    mtm: MainThreadMarker,
}

impl MenuCubugu {
    pub fn kur(k: Kanal) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let _ = KANAL.set(k);
        let oge = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
        oge.button(mtm)?.setTitle(&NSString::from_str("📝"));
        let m = Self { oge, hedef: Hedef::yeni(mtm), mtm };
        m.guncelle(&[]);
        Some(m)
    }

    /// Menüyü yeniden kurar; `hatirlatmalar` en yakın hatırlatmaların satırlarıdır.
    pub fn guncelle(&self, hatirlatmalar: &[String]) {
        let mtm = self.mtm;
        let menu = NSMenu::new(mtm);
        let madde = |baslik: &str, eylem: Option<Sel>| {
            let m = Madde::yeni(mtm);
            m.setTitle(&NSString::from_str(baslik));
            if eylem.is_some() {
                m.hedef_koy(Some(&self.hedef));
                m.eylem_koy(eylem);
            } else {
                m.setEnabled(false);
            }
            m
        };
        menu.addItem(&madde("Not Sohbeti'ni aç  (⌃⌥N)", Some(sel!(ac:))));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        if hatirlatmalar.is_empty() {
            menu.addItem(&madde("Bekleyen hatırlatma yok", None));
        }
        for h in hatirlatmalar {
            menu.addItem(&madde(&format!("🔔 {h}"), None));
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&madde("Çık", Some(sel!(cik:))));
        self.oge.setMenu(Some(&menu));
    }
}

// ---------------------------------------------------------------- Touch ID (LocalAuthentication)

extern_class!(
    /// `LAContext`: güvenli çağrı bildirimleri burada, kimlik sorusu parola yedekli.
    #[unsafe(super(NSObject))]
    #[name = "LAContext"]
    struct Baglam;
);

impl Baglam {
    extern_methods!(
        #[unsafe(method(new))]
        fn yeni() -> Retained<Self>;
        #[unsafe(method(canEvaluatePolicy:error:_))]
        fn yapabilir(&self, politika: LAPolicy) -> Result<(), Retained<NSError>>;
        #[unsafe(method(evaluatePolicy:localizedReason:reply:))]
        fn degerlendir(&self, politika: LAPolicy, neden: &NSString, yanit: &DynBlock<dyn Fn(Bool, *mut NSError)>);
    );
}

/// Touch ID sorar (olmazsa Apple Watch ya da cihaz parolası); sonuç tek seferlik kanaldan gelir.
/// Biyometri de parola da yoksa hemen `false` döner.
pub fn dogrula(neden: &str) -> futures::channel::oneshot::Receiver<bool> {
    let (tx, rx) = futures::channel::oneshot::channel();
    let baglam = Baglam::yeni();
    let politika = LAPolicy::DeviceOwnerAuthentication;
    if baglam.yapabilir(politika).is_err() {
        let _ = tx.send(false);
        return rx;
    }
    let tx = Mutex::new(Some(tx));
    let tutulan = baglam.clone();
    let yanit = RcBlock::new(move |basarili: Bool, _hata: *mut NSError| {
        let _ = &tutulan; // sorgu bitene kadar bağlam yaşasın
        if let Some(t) = tx.lock().ok().and_then(|mut t| t.take()) {
            let _ = t.send(basarili.as_bool());
        }
    });
    baglam.degerlendir(politika, &NSString::from_str(neden), &yanit);
    rx
}

// ---------------------------------------------------------------- Pano (HTML)

/// Genel panodaki HTML (`public.html`); yoksa `None`.
pub fn pano_html() -> Option<String> {
    let t = NSPasteboard::generalPasteboard().stringForType(&NSString::from_str("public.html"))?;
    Some(t.to_string())
}

/// Panoda biçimli (tablo, başlık, liste, alıntı, kalın) HTML varsa Markdown'ı; yoksa `None` (düz metin yapıştırılır).
pub fn pano_markdown() -> Option<String> {
    let h = pano_html().filter(|h| crate::html::yapisal(h))?;
    Some(crate::html::html_md(&h)).filter(|m| !m.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_authentication_sinifi_baglanir() {
        // Ekranda bir şey sormaz: yalnız sınıfın ve seçicinin var olduğunu ve çağrının çökmediğini doğrular.
        let sonuc = Baglam::yeni().yapabilir(LAPolicy::DeviceOwnerAuthentication);
        println!("canEvaluatePolicy: {sonuc:?}");
    }
}
