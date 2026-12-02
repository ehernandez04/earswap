//! User-facing text in English and Spanish.

use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Text {
    pub tip_on: &'static str,
    pub tip_off: &'static str,
    pub connecting_title: &'static str,
    pub connecting_body: &'static str,
    pub timeout_body: &'static str,
    pub error_title: &'static str,
    pub released_title: &'static str,
    pub released_body: &'static str,
    pub connected_title: &'static str,
    /// {calls} is replaced by the calls device name.
    pub connected_body_calls: &'static str,
    pub connected_body: &'static str,
    pub disconnected_title: &'static str,
    /// {dest} is replaced by where the sound goes now.
    pub disconnected_body: &'static str,
    pub disconnected_paused: &'static str,
    pub default_output: &'static str,
    pub not_found: &'static str,
    pub no_bt_control: &'static str,
    pub hotkey_taken: &'static str,
    pub started: &'static str,
    pub left: &'static str,
    pub right: &'static str,
    pub case: &'static str,
    /// {n} is replaced by minutes.
    pub ago: &'static str,
    pub low_battery_title: &'static str,
    /// {levels} is replaced by the battery summary.
    pub low_battery_body: &'static str,
    pub menu_connect: &'static str,
    pub menu_release: &'static str,
    pub menu_autostart: &'static str,
    pub menu_settings: &'static str,
    pub menu_log: &'static str,
    pub menu_exit: &'static str,
}

pub static EN: Text = Text {
    tip_on: "AirPods: on this PC",
    tip_off: "AirPods: not on this PC",
    connecting_title: "Connecting AirPods…",
    connecting_body: "This usually takes about 10 seconds.",
    timeout_body: "They didn't connect. Make sure they're out of the case and near the PC, then try again.",
    error_title: "AirPods",
    released_title: "AirPods released",
    released_body: "Press play on your iPhone, or pick them in its Control Center.",
    connected_title: "AirPods connected to this PC",
    connected_body_calls: "Sound on the AirPods; calls on {calls}.",
    connected_body: "Sound on the AirPods.",
    disconnected_title: "AirPods left this PC",
    disconnected_body: "PC sound now on {dest}.",
    disconnected_paused: "Paused what was playing.",
    default_output: "the default output",
    not_found: "No paired device matches \"{device}\". Pair your AirPods in Bluetooth settings or change \"device\" in the settings.",
    no_bt_control: "Windows didn't let us control the Bluetooth connection ({err}). Automatic switching still works, the shortcut won't.",
    hotkey_taken: "The shortcut {hotkey} is used by another app. Choose another one in the settings.",
    started: "Running. Press {hotkey} or click this icon to bring your AirPods here or send them back.",
    left: "L",
    right: "R",
    case: "Case",
    ago: "{n} min ago",
    low_battery_title: "AirPods battery low",
    low_battery_body: "{levels}",
    menu_connect: "Connect AirPods to this PC",
    menu_release: "Release AirPods",
    menu_autostart: "Start with Windows",
    menu_settings: "Settings…",
    menu_log: "Open log",
    menu_exit: "Exit",
};

pub static ES: Text = Text {
    tip_on: "AirPods: en este PC",
    tip_off: "AirPods: fuera de este PC",
    connecting_title: "Conectando los AirPods…",
    connecting_body: "Suele tardar unos 10 segundos.",
    timeout_body: "No se han conectado. Comprueba que estén fuera del estuche y cerca del PC, y vuelve a intentarlo.",
    error_title: "AirPods",
    released_title: "AirPods soltados",
    released_body: "Dale al play en el iPhone o elígelos en su Centro de control.",
    connected_title: "AirPods conectados a este PC",
    connected_body_calls: "Sonido en los AirPods; llamadas en {calls}.",
    connected_body: "Sonido en los AirPods.",
    disconnected_title: "AirPods fuera de este PC",
    disconnected_body: "Sonido del PC en {dest}.",
    disconnected_paused: "He pausado lo que sonaba.",
    default_output: "la salida predeterminada",
    not_found: "No hay ningún dispositivo emparejado que coincida con \"{device}\". Empareja los AirPods en la configuración de Bluetooth o cambia \"device\" en los ajustes.",
    no_bt_control: "Windows no deja controlar la conexión Bluetooth ({err}). El cambio automático funciona, pero el atajo no.",
    hotkey_taken: "Otra aplicación ya usa el atajo {hotkey}. Elige otro en los ajustes.",
    started: "En marcha. Pulsa {hotkey} o haz clic en este icono para traer los AirPods o devolverlos.",
    left: "Izq.",
    right: "Der.",
    case: "Estuche",
    ago: "hace {n} min",
    low_battery_title: "Batería baja en los AirPods",
    low_battery_body: "{levels}",
    menu_connect: "Conectar AirPods a este PC",
    menu_release: "Soltar AirPods",
    menu_autostart: "Iniciar con Windows",
    menu_settings: "Ajustes…",
    menu_log: "Abrir registro",
    menu_exit: "Salir",
};

pub fn pick(language: &str) -> &'static Text {
    match language.to_ascii_lowercase().as_str() {
        "es" => &ES,
        "en" => &EN,
        _ => {
            // Primary language id 0x0A = Spanish.
            if unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x0A { &ES } else { &EN }
        }
    }
}
