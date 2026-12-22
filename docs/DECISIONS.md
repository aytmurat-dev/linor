# DECISIONS

## Toolchain

Phase 1 kodi bulutdagi Linux konteynerida yozildi, Windows kompyuterida emas.

| Vosita | Versiya | Izoh |
| --- | --- | --- |
| OS | Ubuntu 24.04 x64 | Windows mashinasi yo'q |
| Rust | 1.97.0 stable | target `x86_64-pc-windows-msvc` o'rnatilgan, lekin linker/SDK yo'q |
| Windows yig'ish | `x86_64-pc-windows-gnu`, mingw-w64 | C.3 dagi Visual Studio Build Tools o'rniga, faqat shu konteynerda |
| Windows testlari | Wine 9.0 | haqiqiy Windows 11 o'rnini bosmaydi |
| Node.js | 22.24.0 | |
| pnpm | 10.28.0 | |
| PowerShell | 7.7.1 | `check.ps1` 5.1 da ham ishlaydigan sintaksisda yozilgan |

## Phase 0 holati

Stage 0.1 ning 1–10-pointlari bajarildi. Stage 0.2–0.9 (haqiqiy Windows va VM talab qiladigan sinovlar)
**bajarilmagan**; loyiha egasi to'g'ridan-to'g'ri Phase 1 ni bajarishni topshirgan. Phase 1 kodi
Phase 0 matnida ko'rsatilgan usullarga tayanadi, natijalar esa tasdiqlanmagan. Ro'yxat: `docs/BLOCKERS.md`.

## Point bo'yicha qarorlar

| Point | Hujjatdagi | Ishlatilgan | Sabab |
| --- | --- | --- | --- |
| 1.1.4 | `rand::rngs::OsRng` | `rand::rngs::SysRng` | rand 0.10 da nomi o'zgargan, xulqi bir xil |
| 1.1.8 | `lock`: `on`, `title`, `text` | qo'shimcha `pc_name` maydoni | 1.5.8 qulf ekranida `pc_name`ni talab qiladi (A.3.4) |
| 1.1.11 | eng yangi `typescript` (7.x) | `typescript` 6.0.x | `typescript-eslint` TypeScript 7 ni qo'llamaydi |
| 1.2.2 | iroh 1.x | `=1.7.0`, `default-features = false`, `tls-ring` | Stage 0.2 o'tkazilmagan; `clear_ip_transports`, `bind_addr`, `RelayMode::Disabled` loopback testlarida tekshirildi |
