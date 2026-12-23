# Rele sinovi (Stage 6.1)

**Holati: ikki xil tarmoqda o'tkazilmagan** (server va domen kerak, `docs/BLOCKERS.md` B-7).

| Kalit | Qiymat |
| --- | --- |
| `relay_ok` | o'lchanmagan |
| `relay_rtt_ms` | o'lchanmagan |
| `connect_time_s` | o'lchanmagan |

## Bajarilgan dastlabki tekshiruv

Ishlab chiqish konteynerida, bitta mashina ichida (tarmoqlararo natija emas):

- rasmiy `iroh-relay` 1.7.0 dasturi `--dev` rejimida, `spikes/relay-check`ning `server` va `client` buyruqlari;
- mijoz releni 3,0 soniyada topdi, serverga manzilsiz, faqat rele orqali ulandi (birinchi yo'l `relay`);
- 100 ta so'rovning hammasi to'g'ri qaytdi, keyin yo'l o'zi to'g'ridan-to'g'riga almashdi;
- `deploy/relay/relay.toml` bilan server ishga tushdi va TCP 80, TCP 443, UDP 7842 portlarini ochdi. Sertifikat
  olish sinalmadi (domen yo'q).

## O'tkazish tartibi

1. Maktab tarmog'idagi kompyuterda: `relay-check keygen`, keyin `relay-check server --relay <url> --key <seed>`.
2. Boshqa tarmoqda (masalan telefon interneti): `relay-check client --relay <url> --key <boshqa seed> --peer <ochiq kalit>`.
3. Chiqqan qiymatlar yuqoridagi jadvalga yoziladi.
