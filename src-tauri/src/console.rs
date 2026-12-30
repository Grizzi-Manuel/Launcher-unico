use serde::Serialize;
use std::ptr::{null, null_mut};
use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::*,
};
use windows_sys::Win32::NetworkManagement::WiFi::*;

#[derive(Serialize)]
pub struct Audio {
    level: i32,
    muted: bool,
}
#[derive(Serialize)]
pub struct Status {
    audio: Option<Audio>,
    network: String,
    profiles: Vec<String>,
    game: Option<String>,
}
fn audio(cmd: &str) -> Result<Audio, String> {
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let res = (|| -> windows_core::Result<Audio> {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let out: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            match cmd {
                "up" | "down" => {
                    let value =
                        out.GetMasterVolumeLevelScalar()? + if cmd == "up" { 0.05 } else { -0.05 };
                    out.SetMasterVolumeLevelScalar(value.clamp(0.0, 1.0), null())?;
                }
                "mute" => out.SetMute(!out.GetMute()?.as_bool(), null())?,
                _ => {}
            }
            Ok(Audio {
                level: (out.GetMasterVolumeLevelScalar()? * 100.).round() as i32,
                muted: out.GetMute()?.as_bool(),
            })
        })();
        if initialized {
            CoUninitialize()
        }
        res.map_err(|_| "Dispositivo audio non disponibile.".into())
    }
}
fn wifi(target: Option<&str>) -> Result<Vec<String>, String> {
    let mut names = vec![];
    let mut sent = false;
    unsafe {
        let mut client = null_mut();
        if WlanOpenHandle(2, null(), &mut 0, &mut client) != 0 {
            return Err("Wi-Fi non disponibile.".into());
        }
        let mut list = null_mut();
        if WlanEnumInterfaces(client, null(), &mut list) == 0 && !list.is_null() {
            for device in std::slice::from_raw_parts(
                (*list).InterfaceInfo.as_ptr(),
                (*list).dwNumberOfItems as usize,
            ) {
                let mut profiles = null_mut();
                if WlanGetProfileList(client, &device.InterfaceGuid, null(), &mut profiles) != 0
                    || profiles.is_null()
                {
                    continue;
                }
                for p in std::slice::from_raw_parts(
                    (*profiles).ProfileInfo.as_ptr(),
                    (*profiles).dwNumberOfItems as usize,
                ) {
                    let end = p
                        .strProfileName
                        .iter()
                        .position(|v| *v == 0)
                        .unwrap_or(p.strProfileName.len());
                    let name = String::from_utf16_lossy(&p.strProfileName[..end]);
                    if !sent && target == Some(&name) {
                        let params = WLAN_CONNECTION_PARAMETERS {
                            wlanConnectionMode: wlan_connection_mode_profile,
                            strProfile: p.strProfileName.as_ptr(),
                            dot11BssType: dot11_BSS_type_any,
                            ..Default::default()
                        };
                        sent = WlanConnect(client, &device.InterfaceGuid, &params, null()) == 0;
                    }
                    if !names.contains(&name) {
                        names.push(name)
                    }
                }
                WlanFreeMemory(profiles.cast());
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(client, null());
    }
    if target.is_some() && !sent {
        Err("Connessione non avviata. Controlla il profilo Wi-Fi salvato.".into())
    } else {
        Ok(names)
    }
}
#[tauri::command]
pub async fn quick_status() -> Result<Status, String> {
    crate::run_blocking(|| {
        use windows::Networking::Connectivity::*;
        let network = NetworkInformation::GetInternetConnectionProfile()
            .map(|p| {
                let label = if p.GetNetworkConnectivityLevel().ok()
                    == Some(NetworkConnectivityLevel::InternetAccess)
                {
                    "Online"
                } else {
                    "Rete locale"
                };
                format!("{label} · {}", p.ProfileName().unwrap_or_default())
            })
            .unwrap_or_else(|_| "Connessione non rilevata".into());
        Ok(Status {
            audio: audio("read").ok(),
            network,
            profiles: wifi(None).unwrap_or_default(),
            game: crate::native_launchers::active_title(),
        })
    })
    .await
}
#[tauri::command]
pub async fn quick_audio(action: String) -> Result<Audio, String> {
    crate::run_blocking(move || audio(&action)).await
}
#[tauri::command]
pub async fn quick_network(profile: String) -> Result<(), String> {
    crate::run_blocking(move || wifi(Some(&profile)).map(|_| ())).await
}
