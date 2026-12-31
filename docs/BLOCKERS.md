# BLOCKERS

## B-1. Phase 0 sinov natijalari yo'q (Stage 0.2–0.9)

- **Kutilgan:** Phase 1 boshlanishidan oldin sakkizta hisobot va `direct_ok`, `helper_as_system_ok`,
  `ui_as_user_ok` = `yes`.
- **Amalda:** sinovlar o'tkazilmagan. Ular Windows 11 Enterprise VM va odam ishtirokini talab qiladi.
- **Phase 1 dagi taxminlar:** Stage 0.3 (sessiyada jarayon ishga tushirish), 0.4 (`LinorLock` desktopi,
  Keyboard Filter `Id`lari), 0.8 (Tauri xotirasi) matnda yozilganidek ishlaydi deb olingan.
- **Kerak:** Stage 0.2–0.4 va 0.8 ni `LINOR-S1`da o'tkazish yoki Phase 1 "Tekshiruv" ro'yxatlarini
  to'g'ridan-to'g'ri mahsulot bilan bajarish.
- **AppLocker (5.6):** kod to'liq, lekin o'chiq. Windows 11'da 5.6 ning "Tekshiruv" ro'yxati uchun `consts.rs`dagi
  `APPLOCKER_OK`ni `true` qilib, ikkala paket yig'iladi. 2026-12-23 dagi xatoning (birinchi `enforce` 90 soniyada
  ishlamagan) sababi topildi va tuzatildi (2027-01-01): `AppIDSvc` xizmati ishga tushguncha yoki dastlabki soniyalarida
  yozilgan qoida kuchga kirmaydi, keyingi 2 daqiqada ham xizmat yangi qoidani o'zi sezmaydi. Endi Linor qoidani o'zi tayyorlatadi va
  tayyor fayl yangilanguncha qayta yozadi (`linor-win::applocker`, `SET_RULES`). GitHub'dagi `trials` buni Windows Server 2022, 2025 va Windows 11
  Enterprise (ARM) da tekshiradi. Kundalik dasturlar to'silib qolmasligini hali odam ko'rmagan.
- **Ovoz (6.7):** kod to'liq va yoqiq, avtomatik testlar o'tadi. Haqiqiy mikrofon va karnay bilan 6.7 ning "Tekshiruv"
  ro'yxati (kechikish 1 soniyadan kam, 10 daqiqada o'smaydi) bajarilishi kerak.
- **DNS qoidasi (5.7):** qoida endi manba portiga emas, foydalanuvchiga qaraydi (`LocalUser = D:(A;;CC;;;IU)`), shuning
  uchun GitHub'dagi eski sinov hisobga olinmaydi. Windows 11'da `FW_DNS_TRICK_OK`ni `true` qilib tekshiriladi: o'quvchi
  hisobida `nslookup example.com 8.8.8.8` ishlamaydi, oddiy nomlar va agentning o'z so'rovlari (SYSTEM) esa ochiladi.

## B-2. (yopilgan) Chiqariladigan paketlar MSVC bilan yig'ilmagan

- `.github/workflows/windows.yml` ikkala paketni Windows'da, MSVC bilan yig'adi va `check.ps1`ni yurgizadi.
- Paketlar run sahifasidagi `packages` artefaktida, 14 kun saqlanadi. Ular o'rnatib sinalmagan (B-3).

## B-3. Stage 1.10 ning 2–5-pointlari va 1.3–1.9 "Tekshiruv" ro'yxatlari bajarilmagan

- **Sabab:** ikkita Windows 11 VM, haqiqiy sinf va odam kerak (A.3). `docs/TESTLOG.md` bo'sh.
- **Kerak:** B-2 dagi paketlar bilan 1.10 jadvalidagi sinovlar. `v0.1.0` tegi va `p1-ok` snapshot shundan
  keyin qo'yiladi.

## B-4. Reliz kaliti yo'q (Stage 3.1 ning 2-pointi)

- **Sabab:** maxfiy kalitni faqat dastur egasi yaratadi va saqlaydi. U chat, repozitoriy va CI'ga tushmasligi kerak.
- **Kerak:** `cargo xtask release-keygen --out <repozitoriydan tashqaridagi fayl>`; fayl ikki joyga
  zaxiralanadi; ikkinchi, zaxira kalit ham shu buyruq bilan yaratiladi va oflayn saqlanadi. Buyruq parol so'raydi, fayl
  shu parol bilan shifrlanadi. Ikkala **ochiq** kalit `crates/linor-core/src/consts.rs`dagi `RELEASE_PKS`ga yoziladi.
- **Ungacha:** kompyuterlar `.lnrpkg` paketlarini rad etadi, yangilash o'rnatuvchi bilan bo'ladi. Kalitli
  versiya har kompyuterga bir marta o'rnatuvchi bilan qo'yiladi. `cargo xtask package-*` esa `--unsigned`siz to'xtaydi.

## B-5. UWF sinovi o'tkazilmagan (Stage 0.6)

- **Amalda:** Stage 3.4–3.8 kodi soxta UWF bilan sinaladi, haqiqiy Windows 11 da tekshirilmaydi.
- **Kerak:** Windows 11 Enterprise yoki Education VM'da Stage 0.6 (`scripts/uwf-spike.ps1`; saqlanish, 20 ta qayta yuklash, eritish,
  registry qiymatini saqlash, xizmat rejimi), keyin 3.4–3.8 ning "Tekshiruv" ro'yxatlari.
- **Ungacha:** haqiqiy sinf kompyuterlarida muzlatish yoqilmaydi. `uwf_ok` = `no` chiqsa, 3.4–3.8 olib tashlanadi.
- **Taxminiy qiymatlar:** `consts.rs`dagi `UWF_BOOT_FIX` va `UWF_REGISTRY_COMMIT`, `linor-win::uwf`dagi CIM xususiyat
  nomlari va `get-exclusions` chiqishining ko'rinishi.

## B-6. Kengaytma do'konlarga yuborilmagan (Stage 5.1 ning 6-pointi)

- **Sabab:** Chrome Web Store (bir martalik to'lov) va Edge Add-ons akkauntlarini faqat odam ochadi.
- **Kerak:** `docs/extension-privacy.md` ochiq manzilga joylanadi ("Aloqa" qatoriga haqiqiy manzil yoziladi);
  `pnpm --filter linor-guard zip` bergan `dist/extension/linor-guard-<versiya>.zip` ikkala do'konga "unlisted" qilib
  yuboriladi; berilgan identifikatorlar `consts.rs`dagi `EXT_ID_CHROME` va `EXT_ID_EDGE`ga yoziladi.
- **Ungacha:** identifikatorlar bo'sh, `browser.force_extension` kengaytmani o'rnatmaydi; domen bloki DNS orqali
  ishlaydi, yo'l qoidalari esa faqat qo'lda yuklangan `build:dev` bilan.

## B-7. Rele serveri yo'q (Stage 6.1 ning 1, 4, 5 va 8-pointlari)

- **Sabab:** ochiq IPv4 manzilli server va domen nomini faqat odam oladi.
- **Kerak:** `deploy/relay/README.md` bo'yicha server, `spikes/relay-check` bilan ikki xil tarmoqdan sinov
  (`docs/spikes/relay.md`), manzilni `consts.rs`dagi `DEFAULT_RELAY_URL`ga yozish.
- **Ungacha:** Phase 6 kodi soxta endpoint va bitta mashinadagi rasmiy rele bilan sinaladi. Xonada rele manzili
  yozilmasa, internet yo'li o'chiq turadi va LAN'dagi ish o'zgarmaydi.

## B-8. Kod imzolash sertifikati va ilova belgisi yo'q (Stage 8.6 ning 1 va 5-pointlari)

- **Sabab:** sertifikatni faqat dastur egasi (yuridik yoki jismoniy shaxs) oladi; belgi rasmini ham odam beradi.
- **Kerak:** sertifikat Windows'ning joriy foydalanuvchi omboriga o'rnatiladi va uning SHA-1 izi `LINOR_SIGN_CERT` muhit
  o'zgaruvchisiga yoziladi: shundan keyin `package-*` buyruqlari o'zi imzolaydi. Belgi uchun 1024x1024 PNG:
  `apps/teacher` va `apps/student/ui` papkalarida `pnpm exec tauri icon <fayl>`.
- **Ungacha:** paketlar imzosiz chiqadi va Windows "noma'lum nashriyotchi" ogohlantirishini ko'rsatadi; belgi vaqtinchalik
  (256x256).

## B-9. Tarjimalarni odam ko'rmagan (Stage 8.8 ning 3, 4 va 7-pointlari)

- **Amalda:** `ru.json`ni model tarjima qilgan, `uz-Cyrl.json` avtomatik yaratilgan (`cargo xtask translit`),
  `kaa.json`da o'zbekcha matn turibdi.
- **Kerak:** rus tilini biladigan odam `ru.json`ni o'qib chiqadi; qoraqalpoq tilini biladigan tarjimon `kaa.json`ni beradi
  (kalitlar va `{{...}}` o'zgarmaydi), keyin `LangField.tsx`dagi cheklov olib tashlanadi; har tilda asosiy oynalar ko'zdan
  kechiriladi va sig'magan matnlar qisqartiriladi.
- **Ungacha:** til tanlovida o'zbekcha (lotin va kirill) va ruscha bor.

## B-10. Yakuniy sinov va 1.0.0 (Stage 8.10)

- **Sabab:** haqiqiy maktab sinfi (kamida 20 kompyuter, 3 o'qituvchi), ikki hafta va odam kerak.
- **Tayyor:** kod `0.9.1` versiyasida (birinchi nomzod), avtomatik testlar o'tadi, yo'riqnomalar `docs/manual/`da.
- **Kerak, shu tartibda:** B-1 va B-5 (haqiqiy Windows 11 Enterprise yoki Education'da qulf, muzlatish), B-4 (reliz
  kaliti), B-8 (sertifikat), B-6 (kengaytma), kerak bo'lsa B-7 (rele); keyin `docs/RELEASE.md` bo'yicha paketlar,
  Phase 1-7 dars sinovlari va ikki haftalik tajriba. Natijalar `docs/TESTLOG.md`ga yoziladi.
- **Oxirida:** 8.10 jadvalidagi hamma talab bajarilsa, `cargo xtask set-version 1.0.0` va `v1.0.0` tegi.

## B-11. Aloqa manzili, foydalanish shartlari va huquqshunos xulosasi yo'q

- **Sabab:** ularni faqat dastur egasi hal qiladi. Manzil hammaga ko'rinadi, shartlar esa yuridik hujjat.
- **Kerak:**
  1. Yordam va zaiflik xabarlari uchun haqiqiy manzil (email yoki sahifa): `consts.rs`dagi `SUPPORT_CONTACT` va
     `docs/extension-privacy.md`dagi "Aloqa" qatorlari (o'zbekcha va inglizcha).
  2. Repozitoriy ildizida `LICENSE`: maktab dasturni qanday shartda oladi, nusxalash va kafolat.
  3. Huquqshunos `docs/privacy/notice.md`ni, ilovadagi `about.privacy` matnini va `THIRD_PARTY.md`ni ko'radi. Beshta Rust paketi
     va `lightningcss` MPL-2.0 ostida; ular o'zgartirilmagan holda ishlatiladi.
- **Ungacha:** `cargo xtask package-*` `--unsigned`siz to'xtaydi. Litsenziya matnlari `THIRD_PARTY.md`da to'liq.

## B-12. Masofadan o'rnatish, cheklovlar va fon rasmi haqiqiy kompyuterda sinalmagan (PLAN-NEXT, Phase 9–13)

- **Sabab:** Windows 11 Education o'rnatilgan alohida kompyuter va odam kerak. Bular ishlab chiquvchining kompyuterida
  yurgizilmaydi.
- **Tayyor:** kod, soxta platforma bilan testlar, hujjatlar. `scripts/windows-smoke.ps1` CI'ning vaqtinchalik Windows Server'ida
  kichik MSI'ni o'rnatib o'chiradi va bitta cheklovni (`ConsentPromptBehaviorUser`) qo'yib qaytaradi.
  `scripts/student-trial.ps1` (`trials`) o'sha yerda NSIS va Inno dasturini o'rnatadi, yangilaydi va o'chiradi; oddiy
  foydalanuvchini konsolga kiritib, sakkizta cheklov qiymatini va fon rasmini tekshiradi, ekranini suratga oladi. Bu Windows
  Server 2025: Windows 11 Education'da, Store, Ctrl+Alt+Del va qayta yoqishdan keyingi holat sinalmagan.
- **Kerak, shu tartibda:**
  1. `scripts/windows-soft-spike.ps1` va `scripts/windows-restrict-spike.ps1` sinov kompyuterida (9.2–9.4), natija
     `docs/spikes/next.md`ga (9.5);
  2. 10.8, 11.8 va 12.4 ro'yxatlari, kamida 3 kompyuterda;
  3. AppLocker o'tsa, `APPLOCKER_OK` = `true` alohida commit bilan. Ungacha "Dastur o'rnatilmasin" qisman ishlaydi;
  4. yangi o'quvchi oynalari: qulf ekrani (rang, shaffof rang, rasm), kirishning ikki holati, soat yonidagi menyu va
     boshqarish paytidagi qizil ramka;
  5. bitta haqiqiy dars (kamida 5 kompyuter) va kalitni almashtirish sinovi (13.3), natija `docs/TESTLOG.md`ga.
- **Ungacha:** cheklovlar sukut bo'yicha o'chiq, dastur o'rnatish esa faqat administrator tugmani bosganda ishlaydi. Avval bitta
  kompyuterda ko'riladi.
