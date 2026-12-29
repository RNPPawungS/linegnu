# linegnu

ใช้ LINE ตัวจริงบน Linux โดยรันแอป LINE รุ่น Android ใน [Waydroid](https://waydro.id) linegnu เป็นโปรแกรมภาษา Rust ที่ช่วยตรวจเครื่อง ติดตั้ง เปิด LINE และให้ LINE ทำงานเบื้องหลังเพื่อรับแจ้งเตือน

linegnu ไม่ได้คุยกับเซิร์ฟเวอร์ของ LINE เอง ไม่อ่านข้อความ และไม่กดปุ่มในแอปแทนคุณ ทุกอย่างที่ส่งถึง LINE มาจากแอปทางการ

## สถานะ

ทดสอบกับ Waydroid จำลองเท่านั้น **ยังไม่ได้ทดสอบกับ Waydroid และบัญชี LINE จริง**

| เรื่อง | ข้อมูลที่พบ |
| --- | --- |
| ล็อกอินเป็นอุปกรณ์รอง (sub device) | มีผู้ใช้รายงานว่าได้ โดยยืนยันบนมือถือเครื่องหลัก ([1]) |
| รายชื่อเพื่อนและแชต | มีผู้ใช้รายงานว่าได้ ([1]) |
| แจ้งเตือนบนเดสก์ท็อป | Waydroid 1.6.0 ขึ้นไปส่งต่อให้ได้ แต่ผู้เขียนบทความหนึ่งลองกับระบบ Android มาตรฐานแล้วไม่ขึ้น ([2]) |
| พิมพ์ไทยด้วยคีย์บอร์ดของเครื่อง | ยังไม่พบรายงาน ผู้ใช้ภาษาญี่ปุ่นพบว่า fcitx5 ใช้ไม่ได้ทันที ([1]) |

LINE ไม่ได้ประกาศว่ารองรับ Waydroid เราไม่พบรายงานว่ามีบัญชีถูกระงับเพราะใช้แอปทางการใน Waydroid แต่รับประกันแทน LINE ไม่ได้

[1]: https://note.com/merry_badger5782/n/n3b229db8781e?hl=en
[2]: https://ubuntuhandbook.org/index.php/2025/11/waydroid-1-6-0-forward-notifications-to-desktop/

## ติดตั้ง

ต้องใช้เดสก์ท็อปแบบ Wayland ตัวอย่างนี้สำหรับ Ubuntu และ Debian

1. ติดตั้ง Waydroid ตาม[คู่มือทางการ](https://docs.waydro.id/usage/install-on-desktops) แล้วติดตั้งระบบ Android แบบมี Play Store

   ```sh
   sudo waydroid init -s GAPPS
   sudo systemctl enable --now waydroid-container
   ```

2. ติดตั้ง linegnu (ต้องมี [Rust](https://rustup.rs))

   ```sh
   cargo install --git https://github.com/RNPPawungS/linegnu
   linegnu doctor
   ```

3. ติดตั้ง LINE เลือกทางใดทางหนึ่ง

   - จาก Play Store (แนะนำ): รัน `waydroid show-full-ui` แล้วติดตั้งตามปกติ ครั้งแรก Google อาจให้ลงทะเบียนอุปกรณ์ก่อน
   - จากไฟล์: `linegnu install ไฟล์.apk` รองรับ `.xapk`, `.apks` และ `.apkm` ด้วย ซึ่งต้องมี `adb` ใช้ไฟล์จากแหล่งที่เชื่อถือได้เท่านั้น เพราะแอปนี้จะเข้าถึงบัญชี LINE ของคุณ

4. ให้ LINE อยู่ในเมนูและรับแจ้งเตือนเบื้องหลัง แล้วเปิดใช้งาน

   ```sh
   linegnu setup
   linegnu
   ```

### ล็อกอิน

> **ระวัง:** ในหน้าล็อกอินให้เลือกเป็น **อุปกรณ์รอง (Sub device)** เท่านั้น ถ้าเลือกเป็นเครื่องหลัก มือถือเครื่องเดิมจะใช้บัญชีไม่ได้ และอย่าสมัครบัญชีใหม่ด้วยเบอร์เดิม เพราะอาจทำให้บัญชีเก่าถูกลบ ([ที่มา](https://www.ssdnodes.com/learn/lang/th/line-on-linux-after-the-chrome-extension-ends))

## คำสั่ง

| คำสั่ง | ทำอะไร |
| --- | --- |
| `linegnu` | เปิด LINE |
| `linegnu doctor` | ตรวจเครื่องและบอกวิธีแก้ |
| `linegnu install ไฟล์` | ติดตั้ง LINE จากไฟล์ |
| `linegnu setup` / `unsetup` | เพิ่มหรือถอนเมนูและบริการเบื้องหลัง (`unsetup` ไม่ลบแชต) |
| `linegnu restart` | เปิดใหม่เมื่อค้าง |
| `linegnu stop` | หยุด LINE และ Waydroid |

`setup` เปลี่ยนค่าของ Waydroid สองค่า ซึ่งมีผลกับแอป Android อื่นในเครื่องด้วย: `persist.waydroid.multi_windows=true` (แยกหน้าต่างต่อแอป) และ `persist.waydroid.suspend=false` (ไม่หลับเมื่อปิดหน้าต่าง จึงใช้แรมและแบตเตอรี่ตลอดเวลา) ส่วน `unsetup` ไม่ได้คืนสองค่านี้

## แก้ปัญหา

- **ไม่มีอินเทอร์เน็ตใน Android:** ถ้าใช้ ufw ให้รัน `sudo ufw allow in on waydroid0`, `sudo ufw route allow in on waydroid0` แล้ว `sudo ufw reload`
- **ติดตั้งไม่ได้เพราะเป็นไฟล์ ARM หรือ LINE ปิดตัวเอง:** ติดตั้งตัวแปลง ARM `libndk` ด้วย [waydroid_script](https://github.com/casualsnek/waydroid_script)
- **จอดำบน NVIDIA:** ใช้การ์ดจอในตัว CPU หรือวาดภาพด้วยซอฟต์แวร์
- **พิมพ์ไทยไม่ได้:** ลองเปิดผังแป้นพิมพ์ไทยใน Android ที่ Settings > System > Languages & input > Physical keyboard

## พัฒนา

```sh
cargo test
```

`tests/bin` มี waydroid, systemctl และ adb จำลอง จึงทดสอบได้โดยไม่ต้องติดตั้ง Waydroid
