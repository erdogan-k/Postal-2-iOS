# Postal 2 — iOS Native Port (Rust / Bevy / Metal)

Bu port, kullanıcının kendi yasal **POSTAL 2 (PC / Steam)** oyun dosyalarını kullanarak oyunu iOS (iPhone/iPad) üzerinde **native ARM64 + Metal** olarak çalıştırmak için hazırlanmıştır. Repo içinde telifli hiçbir oyun varlığı bulunmaz.

## Eklenen Bileşenler

- `crates/p2ios/`: `libpostal2_ios.a` (`staticlib`) üreten iOS giriş noktası. Masaüstü pencere modüllerini (`p2game`) doğrudan yeniden kullanır ve oyun verilerini `$HOME/Documents/Postal2` (veya `Documents/` altındaki geçerli klasörler) içinden yükler.
- `crates/p2game/` ve `crates/p2view/`: Dokunmatik kontroller (`touchctl.rs`), FPS/hata logları (`perflog.rs`), mobil kamera temizleme/FXAA (`ui.rs`, `perflog.rs`), iOS tam ekran/home bar gizleme ayarları (`settings.rs`) ve 4x anizotropik filtre (`spawn.rs`) iOS için etkinleştirildi.
- `ios/`: XcodeGen (`project.yml`), `Info.plist` (`UIFileSharingEnabled` açık), dokunmatik ikonlar (`assets/touch/`) ve ilk açılışta oyun dosyalarının nereye kopyalanacağını gösteren yerel UIKit yönlendirme ekranı (`src/main.m`).
- `.github/workflows/ios.yml`: `macos-latest` runner üzerinde `aarch64-apple-ios` derlemesini yapıp imzasız `Postal2-iOS-unsigned.ipa` üretir.

## Nasıl Derlenir ve Kurulur?

1. Bu klasörü kendi GitHub repona push et (`git remote set-url origin <senin-repon>` + `git push`).
2. GitHub'da **Actions → ios → Run workflow** butonuna tıkla.
3. Derleme bitince **Artifacts** bölümünden `postal2-ios-ipa` dosyasını indir (`Postal2-iOS-unsigned.ipa`).
4. `.ipa` dosyasını **AltStore**, **SideStore** veya **TrollStore** ile iPhone/iPad'ine kur.
5. Uygulamayı bir kez aç (iOS **Dosyalar / Files** uygulamasında `iPhone'umda / Postal 2 / Postal2` klasörü otomatik oluşur).
6. Kendi yasal PC/Steam POSTAL 2 kurulumundaki klasörleri (`System`, `Maps`, `Textures`, `Sounds`, `StaticMeshes`, `Animations`, `Music`, `KarmaData`) bu klasöre kopyala ve uygulamayı yeniden aç.

## Sorun Giderme

- Uygulama çökme veya performans loglarını `Dosyalar / Postal 2 / game_log.txt` dosyasına yazar.
- Dokunmatik tuş düzeni `Dosyalar / Postal 2 / touch_layout.txt` dosyasından düzenlenebilir.
