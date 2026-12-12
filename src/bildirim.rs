//! macOS bildirimi (UNUserNotificationCenter, objc2). Yalnız `.app` paketinden çalışırken vardır: paket kimliği
//! yoksa (cargo run, testler) hiçbir şey yapmaz. İzin ilk bildirimde sorulur.

use crate::sistem::{Komut, ilet};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound,
    UNUserNotificationCenter,
};

/// Bildirimi iletir; paket dışında çalışıyorsa `false`. Ekleme sonucu (izin yok, eklenemedi ya da tamam) çekirdeğe
/// `Komut::Bildirim` ile döner.
pub fn gonder(baslik: &str, metin: &str) -> bool {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return false;
    }
    let (baslik, metin) = (baslik.to_owned(), metin.to_owned());
    let merkez = UNUserNotificationCenter::currentNotificationCenter();
    let ayni = merkez.clone();
    let izin = RcBlock::new(move |verildi: Bool, _: *mut NSError| {
        if !verildi.as_bool() {
            return ilet(Komut::Bildirim(metin.clone(), Err("bildirim izni yok".into())));
        }
        let icerik = UNMutableNotificationContent::new();
        icerik.setTitle(&NSString::from_str(&baslik));
        icerik.setBody(&NSString::from_str(&metin));
        icerik.setSound(Some(&UNNotificationSound::defaultSound()));
        let kimlik = NSString::from_str(&format!("not-{}", jiff::Timestamp::now().as_nanosecond()));
        let istek = UNNotificationRequest::requestWithIdentifier_content_trigger(&kimlik, &icerik, None);
        let govde = metin.clone();
        let sonuc = RcBlock::new(move |hata: *mut NSError| {
            let r = if hata.is_null() { Ok(()) } else { Err("bildirim eklenemedi".into()) };
            ilet(Komut::Bildirim(govde.clone(), r));
        });
        ayni.addNotificationRequest_withCompletionHandler(&istek, Some(&sonuc));
    });
    merkez.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &izin,
    );
    true
}
