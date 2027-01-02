<div align="center">

<p>
  <a href="README.md">English</a> · <strong>বাংলা</strong>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="data/assets/hero-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="data/assets/hero-light.svg">
  <img src="data/assets/hero-dark.svg" alt="স্বাধীন — অফলাইন বাংলা টাইপিং এবং পিউর-রাস্ট ভয়েস ডিকটেশন" width="100%">
</picture>

# স্বাধীন (Shadhin)

<p><strong>Linux, Windows ও macOS-এর জন্য দ্রুত, নিরাপদ এবং ১০০% অফলাইন বাংলা কিবোর্ড ও ভয়েস টাইপিং ইঞ্জিন।</strong></p>

<p>
  <a href="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml"><img src="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml/badge.svg" alt="CI Status"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/releases/latest"><img src="https://img.shields.io/github/v/release/rihadjahanopu/shadhin?color=10b981&label=Release" alt="Latest Release"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/releases"><img src="https://img.shields.io/github/downloads/rihadjahanopu/shadhin/total?color=0ea5e9&label=Downloads" alt="Total Downloads"></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-2563eb" alt="MIT OR Apache-2.0"></a>
  <a href="https://github.com/sponsors/rihadjahanopu"><img src="https://img.shields.io/badge/Sponsor-%E2%9D%A4-db2777?logo=githubsponsors&logoColor=white" alt="Sponsor Shadhin"></a>
</p>

<p>
  <a href="#ডাউনলোড"><strong>ডাউনলোড</strong></a> ·
  <a href="#দ্রুত-শুরু"><strong>দ্রুত শুরু</strong></a> ·
  <a href="#অভ্র-ফোনেটিক-টিপস"><strong>ফোনেটিক শিখুন</strong></a> ·
  <a href="#অফলাইন-ভয়েস-টাইপিং"><strong>ভয়েস টাইপিং</strong></a> ·
  <a href="#সমস্যা-সমাধান"><strong>সমস্যা সমাধান</strong></a> ·
  <a href="README.md"><strong>সম্পূর্ণ ইংরেজি ডক্স</strong></a>
</p>

<!-- AUTO:STATS_BN:START -->
| বিল্ট-ইন শব্দভাণ্ডার | ইউনিকোড লেআউট | যুক্তবর্ণ তালিকা | ইমোজি | গ্লোবাল হুক | ক্লাউড টাইপিং কল |
| :---: | :---: | :---: | :---: | :---: | :---: |
| **`99,535`** শব্দ | **`8`** টি | **`238`** টি | **`204`** টি | **`0`** | **`0`** |
<!-- AUTO:STATS_BN:END -->

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/divider-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/divider-light.svg">
    <img src="data/assets/divider-dark.svg" alt="" width="100%">
  </picture>
</p>

**স্বাধীন** একটি আধুনিক বাংলা Input Method Engine (IME), যা নিরাপদ Rust কোর (`bangla-core`)-এর ওপর নির্মিত। আপনার টাইপ করা কোনো অক্ষর ইন্টারনেটে পাঠানো হয় না, কোনো গ্লোবাল কিবোর্ড হুক ব্যবহার করে না, এবং সরাসরি প্রতিটি অপারেটিং সিস্টেমের নিজস্ব IME API দিয়ে কাজ করে।

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/typing-demo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/typing-demo-light.svg">
    <img src="data/assets/typing-demo-dark.svg" alt="স্বাধীন বাংলা টাইপিং প্রিভিউ" width="100%">
  </picture>
</p>

<!-- AUTO:SCREENSHOTS_BN:START -->
### স্ক্রিনশট গ্যালারি

আধুনিক GPUI / `wgpu` ডেস্কটপ সঙ্গী ও Windows 11 Notepad-এ বাংলা ও সিলেটি নাগরী টাইপিংয়ের ঝলক।

<table>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/settings-general.png" alt="সেটিংস — সাধারণ (v0.6.0)" width="100%"><br><strong>সেটিংস — সাধারণ (v0.6.0)</strong><br><sub>স্টার্টার প্রিসেট, বাংলা/ইংরেজি UI, লাইভ অটো-অ্যাপ্লাই ও গোছানো সাইডবার।</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/settings-themes.png" alt="থিম ও কাস্টম কালার বিল্ডার" width="100%"><br><strong>থিম ও কাস্টম কালার বিল্ডার</strong><br><sub>লাইভ থিম প্রিভিউ এবং Nord, Dracula, Catppuccin, Solarized ও AMOLED প্রিসেট।</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/layout-viewer-ansi60.png" alt="ইন্টার‍্যাক্টিভ ANSI 60% কিবোর্ড ভিউয়ার" width="100%"><br><strong>ইন্টার‍্যাক্টিভ ANSI 60% কিবোর্ড ভিউয়ার</strong><br><sub>3D PBT কি-ক্যাপ, লাইভ LED, প্র্যাকটিস মোড, ফিঙ্গার জোন ও শর্টকাট চিপ।</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/typing-bangla-notepad.png" alt="লাইভ বাংলা টাইপিং (Windows 11 Notepad)" width="100%"><br><strong>লাইভ বাংলা টাইপিং (Windows 11 Notepad)</strong><br><sub>নির্ভুল ইউনিকোড আউটপুট ও র‍্যাঙ্কড অফলাইন ডিকশনারি সাজেশন।</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/typing-sylheti-notepad.png" alt="সিলেটি নাগরী সাপোর্ট (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)" width="100%"><br><strong>সিলেটি নাগরী সাপোর্ট (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)</strong><br><sub>অভ্র-সমঞ্জস সিলেটি ফোনেটিক টাইপিং ও আলাদা ৯৫ হাজার শব্দের সাজেশন।</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/top-bar-floating.png" alt="ভাসমান টপ বার (382×44)" width="100%"><br><strong>ভাসমান টপ বার (382×44)</strong><br><sub>মোড, লেআউট, সংখ্যা, ভয়েস ও EN/বা ব্যাজসহ কমপ্যাক্ট ফ্লোটিং ডক।</sub></td>
  </tr>
</table>
<!-- AUTO:SCREENSHOTS_BN:END -->

## কেন স্বাধীন ব্যবহার করবেন?

- **আপনার লেখা জোর করে বদলায় না:** যেমন `sonni` লিখলে `1. সন্নি` সবার আগে সুরক্ষিত থাকে, আর `2. সনি` / `3. শনি` পাশে সাজেশন হিসেবে দেখায়।
- **সম্পূর্ণ অফলাইন ভয়েস ডিকটেশন:** কোনো ক্লাউড API ছাড়াই লোকাল `pure_nn` (Silero VAD + Zipformer BN + ঐচ্ছিক Whisper) দিয়ে বাংলায় কথা বলে লেখা যায়।
- **আধুনিক ছোট টপ বার (`382×44`):** এক ক্লিকে `EN ↔ বা`, **`১২` ↔ `12`** সংখ্যা বদল, লেআউট পরিবর্তন, ইমোজি ও ভয়েস চালু; <kbd>F12</kbd> চাপলে ক্লিক-থ্রু টোস্টে মোড দেখায়।
- **৫টি থিম + কাস্টম কালার বিল্ডার:** *Graphite Dark*, *Avro Classic Blue*, *Emerald Bangla*, *Daylight Paper* এবং নিজের পছন্দের Hex থিম।
- **উপকারী Smart Tools:** বানান যাচাই, যুক্তবর্ণ খোঁজার টুল, কোটি-লক্ষ সংখ্যার বানান কনভার্টার, RAM-only ক্লিপবোর্ড হিস্ট্রি এবং **Unicode ↔ Bijoy ANSI** কনভার্টার।

<p align="center">
  <img src="data/assets/themes-strip.svg" alt="স্বাধীন ডেস্কটপ থিমসমূহ" width="100%">
</p>

---

## ডাউনলোড

সর্বশেষ প্রকাশিত ভার্সনের স্থায়ী ডাউনলোড লিংক:

<table>
  <tr>
    <th width="33%" align="center">🪟 Windows 10/11 · x64</th>
    <th width="33%" align="center">🍎 macOS 13+ · Universal</th>
    <th width="33%" align="center">🐧 Linux · x86_64 &amp; ARM64</th>
  </tr>
  <tr>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.exe"><img src="https://img.shields.io/badge/Download-.exe%20Setup-1677ff?style=for-the-badge&logo=windows&logoColor=white" alt="Windows Setup EXE"></a>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.msi"><code>MSI</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-portable.zip"><code>Portable ZIP</code></a>
      <br><br>
    </td>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.pkg"><img src="https://img.shields.io/badge/Download-.pkg%20Universal-111827?style=for-the-badge&logo=apple&logoColor=white" alt="macOS PKG"></a>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.dmg"><code>DMG</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal-portable.zip"><code>Portable ZIP</code></a>
      <br><br>
    </td>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage"><img src="https://img.shields.io/badge/Download-.AppImage%20x64-e95420?style=for-the-badge&logo=linux&logoColor=white" alt="Linux AppImage"></a>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.deb"><code>.deb</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.rpm"><code>.rpm</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.pkg.tar.zst"><code>Arch</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.tar.gz"><code>.tar.gz</code></a>
      <br><br>
    </td>
  </tr>
</table>

ARM64 (`aarch64`) লিংক, `SHA256SUMS.txt` যাচাইকরণ এবং প্যাকেজ ম্যানেজার স্ট্যাটাস দেখতে [README.md](README.md#downloads) দেখুন।

---

## দ্রুত শুরু

1. আপনার অপারেটিং সিস্টেম অনুযায়ী ইনস্টলার ডাউনলোড ও ইনস্টল করুন।
2. ইনপুট মেথড হিসেবে **Shadhin** সিলেক্ট করুন (Windows-এ ইনস্টলার নিজেই সেট করে দেয়)।
3. **<kbd>F12</kbd>** চাপুন — স্ক্রিনে ছোট টোস্ট দেখাবে **`EN` ইংরেজি** বা **`বা` বাংলা মোড**।
4. লিখে দেখুন: `amar sOnar bangla.` → **`আমার সোনার বাংলা।`**
5. আবার ইংরেজিতে ফিরতে যেকোনো সময় **<kbd>F12</kbd>** চাপুন।

### গুরুত্বপূর্ণ শর্টকাট

| শর্টকাট | কাজ |
| --- | --- |
| <kbd>F12</kbd> | ইংরেজি ও বাংলা মোড বদল (টোস্টসহ) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | লেআউট পরিবর্তন (`Avro Phonetic`, `Probhat`, `Jatiya`, `UniJoy`, `InScript`, `Munir Optima`, `Bornona`) |
| <kbd>F7</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd> | অফলাইন ভয়েস ডিকটেশন চালু / বন্ধ |
| <kbd>F8</kbd> | ভাসমান টপ বার দেখান / লুকান |
| <kbd>F9</kbd> | ইন্টারেক্টিভ কিবোর্ড লেআউট ভিউয়ার |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> | সার্চেবল ইমোজি পিকার |
| <kbd>Tab</kbd> / <kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>9</kbd> | সাজেশন বেছে নেওয়া |

---

## অভ্র ফোনেটিক টিপস

অফিশিয়াল ম্যানুয়াল: [`Bangla Typing with Avro Phonetic.pdf`](Bangla%20Typing%20with%20Avro%20Phonetic.pdf)। নিচের বড়-ছোট অক্ষরের পার্থক্যগুলো মনে রাখলেই খুব দ্রুত বাংলা লিখতে পারবেন:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/avro-keymap-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/avro-keymap-light.svg">
    <img src="data/assets/avro-keymap-dark.svg" alt="অভ্র ফোনেটিক বড়-ছোট অক্ষরের চার্ট" width="100%">
  </picture>
</p>

| কী লিখবেন | আউটপুট | নিয়ম |
| --- | :---: | --- |
| `ami` / `bangla` | `আমি` / `বাংলা` | সহজ ফোনেটিক ও `ng` → `ং` |
| `Omor` / `nodi` / `dUr` | `ওমর` / `নদী` / `দূর` | `O`, `I`/`ee`, `U` কার |
| `raZb` / `brZanD` | `র‍্যাব` / `ব্র্যান্ড` | জোরপূর্বক জ-ফলা `Z` |
| <code>t&#96;&#96;</code> / `ca^d` / `du:kh` | `ৎ` / `চাঁদ` / `দুঃখ` | বিশেষ চিহ্ন |
| `` am`ra `` / `deb,,jani` | `আমরা` / `দেব্জানি` | ব্যাকটিক (`` ` ``) ভাঙা ও `,,` হসন্ত |
| `:smile` / `bhalobasha` | 😊 / `ভালোবাসা` ❤️ | ইনলাইন ইমোজি সার্চ ও হিন্ট |

**সম্পূর্ণ ৩৮টি শর্টকাট, ২৩৮টি যুক্তবর্ণ ও ৫৮টি সাফিক্স তালিকা** দেখতে ইংরেজি [README.md](README.md#avro-phonetic-typing-guide) খুলুন।

---

## অফলাইন ভয়েস টাইপিং

ভয়েস মডেল একবার ডাউনলোড (`bangla_voice_cli setup` অথবা **Settings → Voice**) করলে কোনো ইন্টারনেট ছাড়াই বাংলায় কথা বলে লেখা যায়:

| মুখের কমান্ড | কাজ |
| --- | --- |
| `দাঁড়ি` / `কমা` / `প্রশ্নবোধক` / `আশ্চর্যবোধক` | যতিচিহ্ন (`।`, `,`, `?`, `!`) বসায় |
| `নতুন লাইন` / `নতুন প্যারাগ্রাফ` | লাইন বা প্যারাগ্রাফ ভাঙে |
| `মুছে ফেলো` / `আগের শব্দ মুছো` / `পুরো লাইন মুছো` | ডিক্টেট করা লেখা মুছে ফেলে |
| `মাইক বন্ধ করো` | ভয়েস লিসেনিং বন্ধ করে |

---

## সমস্যা সমাধান

- **<kbd>F12</kbd> কাজ না করলে:** নিশ্চিত করুন যে সক্রিয় উইন্ডোতে **Shadhin** ইনপুট মেথড নির্বাচিত আছে। Linux-এ `./scripts/shadhin-enable-input.sh --force` এবং Windows-এ `powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Doctor` চালিয়ে দেখুন।
- **Linux IBus/Fcitx5-এ না দেখালে:** ইনস্টলের পর সাইন-আউট করে আবার লগ-ইন করুন এবং `make doctor` চালান।
- **ভয়েস চালু না হলে:** `bangla_voice_cli doctor` চালিয়ে মাইক্রোফোন ও মডেল চেক করুন।

আরও বিস্তারিত বিল্ড নির্দেশনা, আর্কিটেকচার, সিকিউরিটি নীতি এবং কন্ট্রিবিউট গাইড দেখতে [README.md](README.md) ও [CONTRIBUTING.md](CONTRIBUTING.md) দেখুন।

---

## লাইসেন্স

স্বাধীনের কোর, ভয়েস, GUI, Windows ও macOS কোড **MIT OR Apache-2.0** লাইসেন্সে উন্মুক্ত ([LICENSE-MIT](LICENSE-MIT) · [LICENSE-APACHE](LICENSE-APACHE))। ঐচ্ছিক C++20 Fcitx5 অ্যাডঅনটি আলাদাভাবে `platforms/linux-fcitx5/`-এ **LGPL-2.1-or-later** হিসেবে রাখা হয়েছে।

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/divider-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/divider-light.svg">
    <img src="data/assets/divider-dark.svg" alt="" width="100%">
  </picture>
</p>

<div align="center">

<sub>বাংলাকে ভালোবেসে নির্মিত · ১০০% অফলাইন · জিরো গ্লোবাল হুক · <a href="#স্বাধীন-shadhin">↑ উপরে ফিরে যান</a></sub>

</div>
