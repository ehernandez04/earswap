<p align="center">
  <img src="assets/logo.png" width="112" alt="EarSwap logo">
</p>

<h1 align="center">EarSwap</h1>

<p align="center">
  <b>Swap your AirPods between your iPhone and Windows with one key.</b><br>
  Battery levels, ear detection and auto-pause on Windows — the closest thing to Apple's automatic switching.<br>
  A free, open-source alternative to paid apps for AirPods on Windows. No drivers, no admin rights, one ~0.5 MB exe.
</p>

<p align="center">
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/ehernandez04/earswap?label=download&color=2ea44f" alt="Latest release"></a>
  <a href="../../releases"><img src="https://img.shields.io/github/downloads/ehernandez04/earswap/total?color=blue" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/made%20with-Rust-orange?logo=rust" alt="Made with Rust">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/ehernandez04/earswap" alt="MIT license"></a>
</p>

<p align="center">
  <a href="../../releases/latest"><b>⬇ Download earswap.exe</b></a> · <a href="#faq">FAQ</a> · <a href="#español">Español</a>
</p>

<p align="center"><img src="docs/demo.gif" width="640" alt="Animated illustration of EarSwap: Ctrl+Alt+A connects the AirPods, the tray shows their battery, playback pauses when a bud comes out, and Ctrl+Alt+A hands them back to the iPhone"><br><sub>Animated illustration built from the app's own icons and messages</sub></p>

## Why

You use AirPods with your iPhone *and* your Windows laptop. On a Mac they'd follow you around; on Windows you dig through Bluetooth settings every time, the PC keeps blasting sound out of the speakers when the AirPods leave, and you never know their battery. EarSwap fixes that from the system tray.

## What it does

AirPods switch automatically between Apple devices, but Windows isn't part of that. EarSwap fills the gap from the PC side:

- **`Ctrl+Alt+A` (or a click on the tray icon) toggles:**
  - AirPods away → asks Windows to connect them to this PC.
  - AirPods on this PC → releases them, so your iPhone can take them back (press play on the iPhone).
- **When the AirPods connect**, the PC's sound moves to them. Optionally, calls (Teams, Zoom…) stay on another headset, since the AirPods' microphone sounds poor on Windows.
- **When the AirPods leave** (you released them, or the iPhone took them), whatever was playing on the PC is paused and the sound moves to your other headset instead of blasting out of the speakers. Bring them back with the shortcut and playback resumes.
- **AirPods battery** (left, right, case, charging) in the tray tooltip and menu, with a low-battery warning.
- **Ear detection** while they're on this PC: take a bud out and playback pauses, put it back and it resumes.
- Tray icon (white = on this PC, grey = not, blinking = connecting), notifications, optional start with Windows.

It works with any Bluetooth headphones, not only AirPods: set `device` in the settings.

## What it can't do

Noise control (ANC / transparency / adaptive) can't be changed from a normal Windows app: it uses an L2CAP channel that Windows doesn't open for apps (only RFCOMM). Press and hold the AirPods stem instead; it works while connected to Windows.

The PC can't grab the AirPods by itself when you press play: Apple's automatic switching uses a private protocol between Apple devices. That's why you use the shortcut. Connecting takes Windows about 10 seconds; most of that is the AirPods leaving the iPhone and the Bluetooth handshake. If the first request is missed, it's sent once more automatically.

## Install

1. Download `earswap.exe` from the [latest release](../../releases/latest).
2. Run it. Windows SmartScreen may warn that the app is unrecognised (it isn't code-signed yet): *More info → Run anyway*. The exe is built from this repository by GitHub Actions; you can check the build log of each release.
3. Right-click the tray icon → **Start with Windows** if you want it on every login.

Requirements: Windows 10 or 11 and AirPods (or other headphones) already paired in Bluetooth settings. No admin rights, nothing else to install.

## Settings

Right-click the tray icon → **Settings…** opens `%APPDATA%\EarSwap\config.toml`. Changes apply the next time you open the tray menu.

| Setting | Default | |
|---|---|---|
| `device` | `"AirPods"` | Part of your headphones' name as shown in *Settings → Sound* |
| `calls_device` | `""` | Optional headset for calls, and for all sound when the AirPods leave (e.g. `"Jabra"`) |
| `hotkey` | `"Ctrl+Alt+A"` | Modifiers `Ctrl`, `Alt`, `Shift`, `Win` + a letter, digit or `F1`–`F24` |
| `pause_on_disconnect` | `true` | Pause what's playing when the AirPods leave |
| `resume_on_connect` | `true` | Resume it when they come back (within 30 min) |
| `ear_detection` | `true` | AirPods: pause when a bud comes out, resume when it goes back in |
| `low_battery` | `20` | AirPods: warn at this % (`0` = never) |
| `notifications` | `true` | Show a notification on every change |
| `language` | `"auto"` | `"auto"`, `"en"` or `"es"` |

Log: `%LOCALAPPDATA%\EarSwap\earswap.log` (tray menu → **Open log**). It lists your audio outputs at startup, which helps when the device isn't found.

## How it works

- **Connect / release**: the Bluetooth audio driver's kernel-streaming property set (`KSPROPSETID_BtAudio`, one-shot reconnect / disconnect), reached from the audio endpoint through its device topology. It's the same request Windows' own *Connect* button ends up sending.
- **Default output**: `IPolicyConfig::SetDefaultEndpoint`, the undocumented interface the Sound settings use.
- **Detecting the switch**: `IMMNotificationClient` device-state events, no polling.
- **Battery and ear detection**: the Bluetooth LE "proximity pairing" advertisements AirPods broadcast for iPhones (Apple company id `0x004C`, type `0x07`), read with a passive `BluetoothLEAdvertisementWatcher`. Nothing is sent to the AirPods. The strongest signal of your model is used, so someone else's identical AirPods very close by could be picked up. `cargo run --example ble_scan` prints these messages for debugging.
- **Pausing**: `GlobalSystemMediaTransportControlsSessionManager` (the media controls behind the volume flyout).

Written in Rust with Microsoft's [`windows`](https://github.com/microsoft/windows-rs) crate. A single ~0.5 MB executable with no runtime to install.

## FAQ

**Can it switch noise cancellation / transparency?**
Not from a normal Windows app — see [What it can't do](#what-it-cant-do). Press and hold the AirPods stem; it works on Windows too. On your iPhone (*Settings → your AirPods → Press and Hold AirPods*) you choose which modes it cycles through.

**Why doesn't my iPhone take the AirPods back right away?**
The iPhone only grabs them when you start playing something on it, and only if *Settings → your AirPods → Connect to This iPhone* is set to *Automatically*. Or pick them in Control Center → AirPlay.

**Does it work with other headphones?**
Switching, auto-pause and the shortcut work with any Bluetooth headphones: set `device` to part of their name. Battery and ear detection need AirPods (Apple-made Beats may work too, but are untested).

**Is it safe?**
It only talks to Windows' own audio and Bluetooth APIs, never to the internet, and needs no admin rights or drivers. The code is short and MIT-licensed — have a look.

**Which AirPods are supported?**
Developed and tested with AirPods Pro 3. Connecting/switching should work with any model; if battery or ear detection look wrong on yours, please open an issue with the output of `cargo run --example ble_scan`.

## Build

```
cargo build --release
```

Needs Rust (MSVC toolchain) and the Visual Studio Build Tools. Icons are generated by `tools/make-icons.ps1`, and the demo animation by `tools/make-demo.py` (Python + Pillow).

## Contributing

Issues, ideas and pull requests are welcome — especially reports from other AirPods / Beats models. If your headphones aren't detected, please attach the start of the log (the `output:` lines).

## License

[MIT](LICENSE). Not affiliated with or endorsed by Apple. AirPods and iPhone are trademarks of Apple Inc.

---

## Español

Pasa tus AirPods del iPhone al PC con Windows y viceversa con una tecla.

### Por qué

Usas los AirPods con el iPhone *y* con el portátil Windows. En un Mac te seguirían solos; en Windows tienes que entrar en los ajustes de Bluetooth cada vez, el PC sigue sonando a todo volumen por los altavoces cuando los AirPods se van y nunca sabes cuánta batería les queda. EarSwap lo resuelve desde la bandeja del sistema.

### Qué hace

- **`Ctrl+Alt+A`** (o un clic en el icono): si los AirPods están fuera, los conecta al PC; si están en el PC, los suelta para que el iPhone los recupere (dale al play en el iPhone).
- **Al conectarse**, el sonido del PC va a los AirPods; las llamadas pueden seguir en otros auriculares (`calls_device`).
- **Batería** de cada auricular y del estuche en el icono, con aviso de batería baja.
- **Detección de oreja**: al quitarte un auricular se pausa y al ponértelo se reanuda.
- **Al irse**, pausa lo que sonaba y pasa el sonido a los otros auriculares; al volver, lo reanuda.
- Icono blanco = en el PC, gris = fuera. Avisos e inicio con Windows opcionales.

Descarga `earswap.exe` en [Releases](../../releases). Si Windows SmartScreen avisa: *Más información → Ejecutar de todas formas*. Los ajustes están en `%APPDATA%\EarSwap\config.toml` (menú del icono → **Ajustes…**).

### Preguntas frecuentes

**¿Puede cambiar la cancelación de ruido o el modo ambiente?**
No desde una app normal de Windows: ese control usa un canal L2CAP que Windows no abre a las aplicaciones (solo RFCOMM). Mantén pulsado el tallo de los AirPods; también funciona con ellos conectados a Windows. En el iPhone (*Ajustes → tus AirPods → Mantener pulsado*) eliges qué modos va alternando.

**¿Por qué el iPhone no recupera los AirPods al momento?**
El iPhone solo se conecta a ellos cuando empiezas a reproducir algo en él, y solo si en *Ajustes → tus AirPods → Conectar a este iPhone* está elegido *Automáticamente*. También puedes elegirlos en el Centro de control → AirPlay.

**¿Funciona con otros auriculares?**
El cambio, la pausa automática y el atajo funcionan con cualquier auricular Bluetooth: pon en `device` parte de su nombre. La batería y la detección de oreja necesitan AirPods (los Beats de Apple quizá también, pero no se han probado).

**¿Es seguro?**
Solo usa las API de audio y Bluetooth del propio Windows, nunca se conecta a internet y no necesita permisos de administrador ni drivers. El código es corto y tiene licencia MIT: puedes revisarlo.

**¿Qué AirPods son compatibles?**
Está desarrollado y probado con AirPods Pro 3. Conectar y cambiar deberían funcionar con cualquier modelo; si la batería o la detección de oreja salen mal con los tuyos, abre un issue con la salida de `cargo run --example ble_scan`.

No está afiliado a Apple ni cuenta con su respaldo. AirPods e iPhone son marcas de Apple Inc.
