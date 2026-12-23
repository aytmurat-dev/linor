# Linor Relay

Maktabdan tashqaridagi o'qituvchi va sinf kompyuterlari orasida shifrlangan paketlarni uzatadigan server.
U buyruqlarni o'qiy olmaydi. Dastur: `iroh-relay` 1.7.0, Linor ishlatadigan iroh bilan bir xil versiya.

## Kerak bo'ladi

- Ubuntu LTS serveri: ochiq IPv4 manzil, kamida 1 vCPU va 1 GB xotira, x86_64 yoki ARM64 (aarch64).
- Shu IPv4 manzilga yo'naltirilgan domen nomi (A yozuvi), masalan `relay.example.uz`.
- Sertifikat xizmati (Let's Encrypt) uchun email manzil.

## Ochiladigan portlar

| Port | Nima uchun |
| --- | --- |
| TCP 443 | rele va TLS sertifikatini olish |
| TCP 80 | o'quvchi tarmog'i internetni cheklayotganini aniqlash |
| UDP 7842 | kompyuterning tashqi manzilini aniqlash (to'g'ridan-to'g'ri yo'l uchun) |
| TCP 22 | SSH (faqat server egasi uchun) |

## O'rnatish

1. Domen serverga yo'naltirilganini tekshiring: `getent ahostsv4 relay.example.uz` server manzilini ko'rsatadi.
2. Server provayderining firewall'ida yuqoridagi portlarni oching. Serverda `ufw` ishlatilsa:

   ```bash
   sudo ufw allow 22/tcp && sudo ufw allow 80/tcp && sudo ufw allow 443/tcp && sudo ufw allow 7842/udp
   sudo ufw enable
   ```

3. Shu papkani serverga ko'chiring va bajaring:

   ```bash
   sudo RELAY_HOSTNAME=relay.example.uz CONTACT_EMAIL=admin@example.uz ./install.sh
   ```

   Skript rasmiy dasturni yuklab oladi va uning SHA-256 yig'indisini tekshiradi.

4. Avtomatik xavfsizlik yangilanishlarini yoqing:

   ```bash
   sudo apt-get install -y unattended-upgrades && sudo dpkg-reconfigure -plow unattended-upgrades
   ```

## Tekshirish

1. Bir-ikki daqiqadan keyin `curl -I https://relay.example.uz/ping` sertifikat xatosisiz javob beradi.
   Javob bo'lmasa: `journalctl -u linor-relay -n 50`.
2. `sudo reboot` dan keyin 1-qadam yana ishlaydi.
3. Ikki xil tarmoqdagi kompyuterlarda `spikes/relay-check` (`cargo run -- keygen`, `server`, `client`).
   Natija `docs/spikes/relay.md`ga yoziladi.
4. Tashqi mavjudlik tekshiruvi (istalgan xizmat) har 5 daqiqada `https://relay.example.uz/ping`ni so'raydi.

Server manzili `https://relay.example.uz` ko'rinishida `crates/linor-core/src/consts.rs`dagi
`DEFAULT_RELAY_URL`ga yoziladi.

## Yangilash va o'chirish

- Linor boshqa iroh versiyasiga o'tsa, `install.sh`dagi versiya va yig'indilar ham yangilanadi; keyin skript
  qayta bajariladi.
- O'chirish: `sudo systemctl disable --now linor-relay`.

## Cheklov

Rele ochiq: manzilini bilgan har kim undan foydalana oladi, lekin sinf kompyuterlariga ruxsatnomasiz ulana olmaydi.
Trafik begonalar hisobiga oshib ketsa, `relay.toml`da `access.allowlist` yoqiladi (iroh-relay hujjatiga qarang).
