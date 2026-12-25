# Linor

Maktab kompyuter xonasi uchun dastur: o'qituvchi o'z kompyuteridan o'quvchilar ekranini ko'radi, qulflaydi, internet va
dasturlarni cheklaydi, fayl tarqatadi va yig'adi. Faqat Windows 11.

> **0.9.1 — sinov versiyasi.** Haqiqiy sinfda hali tekshirilmagan ([BLOCKERS](docs/BLOCKERS.md), [TESTLOG](docs/TESTLOG.md)).

| Papka | Nima |
| --- | --- |
| `apps/teacher` | o'qituvchi ilovasi (Tauri, React) |
| `apps/student` | o'quvchi kompyuteri: `launcher` (Windows xizmati), `agent`, `helper` (qulf va ekran), `ui`, `nmh` (brauzer bilan aloqa), `setup` (o'rnatuvchi) |
| `crates` | umumiy qism: `linor-core` (hujjatlar, qoidalar, `consts.rs`), `linor-net` (iroh), `linor-store` (SQLite), `linor-win` (Windows API) |
| `extension` | brauzer kengaytmasi (Chrome, Edge) |
| `locales` | hamma matnlar; `uz-Cyrl.json` yaratiladi, qo'lda yozilmaydi |
| `deploy/relay` | internet orqali dars uchun server |
| `xtask` | yig'ish va yordamchi buyruqlar: `cargo xtask --help` |

## Yig'ish

Kerak: Windows 11, Visual Studio Build Tools (C++), Rust (`rust-toolchain.toml`dagi versiyasi o'zi o'rnatiladi), Node.js 22,
pnpm 10.

```
pnpm install --frozen-lockfile
powershell -File scripts/check.ps1          # hamma tekshiruv; -Fast: faqat o'zgargan qismlar
cargo xtask package-student --unsigned      # dist/student/linor-student-setup.exe
cargo xtask package-teacher --unsigned      # dist/teacher/
```

`--unsigned` paketlar faqat sinov uchun. Haqiqiy reliz: [docs/RELEASE.md](docs/RELEASE.md).

O'zgargandan keyin: `locales/uz-Latn.json` → `cargo xtask translit`; `linor-core`dagi protokol turlari →
`cargo xtask gen-ts`; kutubxonalar → `cargo xtask licenses`.

## Muhit o'zgaruvchilari

| Nomi | Nima uchun |
| --- | --- |
| `LINOR_SIGN_CERT` | kod imzolash sertifikatining SHA-1 izi (`package-*`) |
| `LINOR_DATA_DIR` | o'quvchi dasturlarining ma'lumotlar papkasi; faqat ishlab chiqishda |
| `LINOR_PAYLOAD`, `LINOR_COMMIT` | `xtask` o'zi beradi: o'rnatuvchi ichidagi fayllar va logdagi commit |
| `CARGO_BUILD_TARGET` | boshqa maqsad uchun yig'ish |

## O'chirib qo'yilgan qismlar

Hammasi `crates/linor-core/src/consts.rs`da. Har biri sinovdan yoki dastur egasining qaroridan keyin yoqiladi:

| Nomi | Hozir | Nimani ochadi |
| --- | --- | --- |
| `RELEASE_PKS` | bo'sh | `.lnrpkg` bilan yangilash (B-4) |
| `SUPPORT_CONTACT` | bo'sh | yordam manzili; usiz reliz chiqmaydi (B-11) |
| `UWF_OK` | `false` | muzlatish (B-5) |
| `APPLOCKER_OK` | `false` | AppLocker (B-1) |
| `FW_DNS_TRICK_OK` | `false` | tashqi DNS'ni yopish (B-1) |
| `EXT_ID_CHROME`, `EXT_ID_EDGE` | bo'sh | kengaytmani majburiy o'rnatish (B-6) |
| `DEFAULT_RELAY_URL` | bo'sh | hamma maktab uchun bitta rele (B-7); bitta maktabniki ilovada yoziladi |

## Hujjatlar

- [Administrator](docs/manual/admin.md), [o'qituvchi](docs/manual/teacher.md), [nosozliklar](docs/manual/troubleshooting.md)
- [Xavfsizlik](docs/SECURITY.md), [o'quvchilar uchun xabar namunasi](docs/privacy/notice.md)
- [Reliz](docs/RELEASE.md), [reja](docs/PLAN.md), [qarorlar](docs/DECISIONS.md), [rele serveri](deploy/relay/README.md)
