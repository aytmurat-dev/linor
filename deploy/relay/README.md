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
2. `systemd-analyze security linor-relay` xizmatning cheklovlarini ko'rsatadi; xizmat ishlab turganini
   `systemctl status linor-relay` bilan tekshiring.
3. `sudo reboot` dan keyin 1-qadam yana ishlaydi.
4. Ikki xil tarmoqdagi kompyuterlarda `spikes/relay-check` (`cargo run -- keygen`, `server`, `client`).
   Natija `docs/spikes/relay.md`ga yoziladi.
5. Tashqi mavjudlik tekshiruvi (istalgan xizmat) har 5 daqiqada `https://relay.example.uz/ping`ni so'raydi.

Server manzili `https://relay.example.uz` ko'rinishida dasturning "Internet" sahifasida saqlanadi. Hamma maktabga bitta
rele berilsa, u yig'ishdan oldin `crates/linor-core/src/consts.rs`dagi `DEFAULT_RELAY_URL`ga ham yoziladi.

## Kuzatish

`unattended-upgrades` relening o'zini yangilamaydi, shuning uchun server egasi:

- <https://github.com/n0-computer/iroh/releases> sahifasidagi yangi versiyalarga obuna bo'ladi (GitHub'da "Watch" >
  "Releases") va <https://rustsec.org/packages/iroh-relay.html>ni oyda bir marta ko'radi. Relega tegishli xavfsizlik
  tuzatishi chiqsa, dastur egasiga xabar beradi: versiya Linor bilan birga yangilanadi.
- Provayder panelida trafik va CPU uchun ogohlantirish qo'yadi: odatdagi oylik trafikning yarmi bir kunda ketsa, rele
  begonalar tomonidan ishlatilayotgan bo'lishi mumkin (pastdagi "Cheklov").
- Oyda bir marta `df -h /` va `journalctl --disk-usage`ni ko'radi; disk to'lsa sertifikat yangilanmaydi.

## Yangilash va o'chirish

- Linor boshqa iroh versiyasiga o'tsa, `install.sh`dagi versiya va yig'indilar ham yangilanadi; keyin skript
  qayta bajariladi. Domen, email va token o'rnatishdagidek beriladi: `RELAY_TOKEN` unutilsa, rele hammaga ochiladi.
- `relay.toml` server egasi o'zgartirgan bo'lsa, skript ogohlantiradi va eskisini `/etc/linor-relay/relay.toml.bak`
  qilib saqlaydi. Kerakli qatorlarni ko'chirib, `sudo systemctl restart linor-relay` bajaring.
- Yangi versiya ishga tushmasa, oldingisiga qaytish:

  ```bash
  sudo cp -p /usr/local/bin/iroh-relay.prev /usr/local/bin/iroh-relay
  sudo cp -p /etc/linor-relay/relay.toml.bak /etc/linor-relay/relay.toml   # bu fayl bo'lsa
  sudo systemctl restart linor-relay
  ```

- O'chirish: `sudo systemctl disable --now linor-relay`.

## Cheklov

Tokensiz o'rnatilgan rele ochiq: manzilini bilgan har kim undan foydalana oladi, lekin sinf kompyuterlariga
ruxsatnomasiz ulana olmaydi. Bitta mijoz sekundiga 5 MB dan ko'p yubora olmaydi (`relay.toml`, `[limits.client.rx]`).

Begonalarni to'sish uchun token qo'yiladi:

1. Token yarating: `openssl rand -hex 24`.
2. Dasturning "Internet" sahifasida rele manzilini token bilan saqlang:
   `https://relay.example.uz/?token=<token>`. Sinf kompyuterlari uni maktab tarmog'ida oladi, shuning uchun
   hamma kompyuter yangi manzilni olguncha kuting (0.9.1 dan eski dastur bunday manzilni qabul qilmaydi).
3. `install.sh`ni shu token bilan qayta bajaring: `sudo RELAY_HOSTNAME=... CONTACT_EMAIL=... RELAY_TOKEN=<token> ./install.sh`.

Token xonadagi har bir kompyuterga ma'lum, u parol emas: faqat begona trafikni to'sadi. Token oshkor bo'lsa,
yangisi bilan shu uch qadam takrorlanadi.
