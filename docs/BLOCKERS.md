# BLOCKERS

## B-1. Phase 0 sinov natijalari yo'q (Stage 0.2–0.9)

- **Kutilgan:** Phase 1 boshlanishidan oldin sakkizta hisobot va `direct_ok`, `helper_as_system_ok`,
  `ui_as_user_ok` = `yes`.
- **Amalda:** sinovlar o'tkazilmagan. Ular Windows 11 Enterprise VM va odam ishtirokini talab qiladi.
- **Phase 1 dagi taxminlar:** Stage 0.3 (sessiyada jarayon ishga tushirish), 0.4 (`LinorLock` desktopi,
  Keyboard Filter `Id`lari), 0.8 (Tauri xotirasi) matnda yozilganidek ishlaydi deb olingan.
- **Kerak:** Stage 0.2–0.4 va 0.8 ni `LINOR-S1`da o'tkazish yoki Phase 1 "Tekshiruv" ro'yxatlarini
  to'g'ridan-to'g'ri mahsulot bilan bajarish.

## B-2. Chiqariladigan paketlar MSVC bilan yig'ilmagan (Stage 1.7, 1.8, 1.10)

- **Kutilgan:** `package-student` va `package-teacher` Windows'da, C.3 dagi vositalar bilan bajariladi.
- **Amalda:** paketlar shu konteynerda GNU vositalari bilan yig'ildi. Ular faqat yig'ish yo'lini tekshiradi:
  `linor-student-ui.exe` va `linor-teacher.exe`ga `WebView2Loader.dll` kerak, u paketga kirmaydi.
- **Kerak:** Windows mashinasida `cargo xtask package-student` va `cargo xtask package-teacher`.

## B-3. Stage 1.10 ning 2–5-pointlari va 1.3–1.9 "Tekshiruv" ro'yxatlari bajarilmagan

- **Sabab:** ikkita Windows 11 VM, haqiqiy sinf va odam kerak (A.3). `docs/TESTLOG.md` bo'sh.
- **Kerak:** B-2 dagi paketlar bilan 1.10 jadvalidagi sinovlar. `v0.1.0` tegi va `p1-ok` snapshot shundan
  keyin qo'yiladi.
