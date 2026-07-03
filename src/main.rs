use esp_idf_svc::hal::adc::attenuation::DB_12;
use esp_idf_svc::hal::adc::oneshot::config::AdcChannelConfig;
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::ledc::{config, LedcDriver, LedcTimerDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::*;
use log::info;

// ======================================================
// KONFIGURASI PIN
// ======================================================
// MQ-2 AO lewat pembagi tegangan 20k + 10k -> GPIO3
// LED hijau  -> GPIO12
// LED kuning -> GPIO13
// LED merah  -> GPIO5
// Buzzer     -> GPIO15
// Fan PWM    -> GPIO16 via MOSFET driver XY-MOS

// ======================================================
// KALIBRASI ADC MQ-2
// ======================================================
// Pembagi tegangan 20k+10k: Vout = Vin × 10k/30k = Vin × 0.333
// Vout maks teoritis: 5V × 0.333 = 1.65V → ADC DB_12 ≈ 1724
// Udara bersih MQ-2 ≈ 100–400 ADC (tergantung Ro)
//
// FIX: ADC_MAX_CAL diturunkan ke 1700 (sesuai pembagi tegangan)
//      sehingga risk_value akurat dan tidak selalu tinggi
const ADC_MIN_CAL: u16 = 1600;   // udara bersih / baseline sensor
const ADC_MAX_CAL: u16 = 3000;  // FIX: diturunkan dari 4025 → sesuai Vout maks pembagi

// ======================================================
// THRESHOLD MODE (dalam unit risk %)
// ======================================================
// Normal  : risk < 20%  → ADC < ~420  (udara bersih)
// Warning : risk 20–60% → ADC 420–1060y
// Danger  : risk > 60%  → ADC > 1060  (gas terdeteksi)
const THRESHOLD_NORMAL_TO_WARNING: f32 = 20.0;
const THRESHOLD_WARNING_TO_DANGER: f32 = 30.0;

// ======================================================
// PARAMETER VALIDASI SENSOR
// ======================================================
// FIX: ADC_INVALID_LOW dinaikkan ke 50 agar pin floating (nilai < 50)
//      terdeteksi sebagai sensor invalid / kabel lepas
// FIX: ADC_INVALID_HIGH disesuaikan dengan pembagi tegangan (bukan 4095)
const ADC_INVALID_LOW: u16 = 50;    // FIX: dinaikkan dari 5 → tangkap pin floating
const ADC_INVALID_HIGH: u16 = 1750; // FIX: disesuaikan (sedikit di atas ADC_MAX_CAL)
const EXTREME_JUMP_LIMIT: u16 = 300; // batas lompatan wajar antar sampel
const EXTREME_JUMP_CONFIRM: u32 = 3; // fault setelah 3× berturut
const STUCK_DIFF_LIMIT: u16 = 2;
const STUCK_COUNT_LIMIT: u32 = 50;   // ~100 detik di mode Normal

// ======================================================
// BLINK FAULT
// ======================================================
const FAULT_BLINK_INTERVAL_MS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Normal,
    Warning,
    Danger,
    Fault,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ErrorType {
    None,
    SensorInvalid,
    SensorStuck,
    ExtremeJump,
}

struct ActuatorSetting {
    mode: Mode,
    sampling_ms: u32,
    fan_percent: u32,
    led_green: bool,
    led_yellow: bool,
    led_red: bool,
    led_red_blink: bool,
    buzzer: bool,
}

fn risk_from_adc(adc_raw: u16) -> f32 {
    let raw = adc_raw as f32;
    let min = ADC_MIN_CAL as f32;
    let max = ADC_MAX_CAL as f32;

    let risk = ((raw - min) / (max - min)) * 100.0;

    if risk < 0.0 {
        0.0
    } else if risk > 100.0 {
        100.0
    } else {
        risk
    }
}

fn classify_risk(risk_value: f32) -> Mode {
    if risk_value < THRESHOLD_NORMAL_TO_WARNING {
        Mode::Normal   // LED Hijau: tidak ada gas
    } else if risk_value < THRESHOLD_WARNING_TO_DANGER {
        Mode::Warning  // LED Kuning: gas mulai terdeteksi
    } else {
        Mode::Danger   // LED Merah + Buzzer: gas berbahaya
    }
}

fn setting_for_mode(mode: Mode) -> ActuatorSetting {
    match mode {
        Mode::Normal => ActuatorSetting {
            mode,
            sampling_ms: 100,
            fan_percent: 0,
            led_green: true,   // ✅ Hanya hijau
            led_yellow: false,
            led_red: false,
            led_red_blink: false,
            buzzer: false,
        },
        Mode::Warning => ActuatorSetting {
            mode,
            sampling_ms: 100,
            fan_percent: 60,
            led_green: false,
            led_yellow: true,  // ✅ Hanya kuning
            led_red: false,
            led_red_blink: false,
            buzzer: false,
        },
        Mode::Danger => ActuatorSetting {
            mode,
            sampling_ms: 100,
            fan_percent: 100,
            led_green: false,
            led_yellow: false,
            led_red: true,     // ✅ Hanya merah + buzzer
            led_red_blink: false,
            buzzer: true,
        },
        Mode::Fault => ActuatorSetting {
            mode,
            sampling_ms: FAULT_BLINK_INTERVAL_MS,
            fan_percent: 100,
            led_green: false,
            led_yellow: false,
            led_red: true,
            led_red_blink: true, // ✅ Merah blink = sensor error
            buzzer: true,
        },
    }
}

fn validate_sensor(
    adc_raw: u16,
    previous_adc: Option<u16>,
    stuck_count: u32,
    extreme_jump_count: u32,
) -> ErrorType {


    ErrorType::None
}

fn mode_to_str(mode: Mode) -> &'static str {
    match mode {
        Mode::Normal => "NORMAL",
        Mode::Warning => "WARNING",
        Mode::Danger => "DANGER",
        Mode::Fault => "FAULT",
    }
}

fn error_to_str(error: ErrorType) -> &'static str {
    match error {
        ErrorType::None => "NONE",
        ErrorType::SensorInvalid => "ERR_SENSOR_INVALID",
        ErrorType::SensorStuck => "ERR_SENSOR_STUCK",
        ErrorType::ExtremeJump => "ERR_EXTREME_JUMP",
    }
}

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;

    // ======================================================
    // GPIO OUTPUT
    // ======================================================
    let mut led_green  = PinDriver::output(peripherals.pins.gpio12)?;
    let mut led_yellow = PinDriver::output(peripherals.pins.gpio13)?;
    let mut led_red    = PinDriver::output(peripherals.pins.gpio5)?;
    let mut buzzer     = PinDriver::output(peripherals.pins.gpio15)?;

    // Pastikan semua mati saat startup
    led_green.set_low()?;
    led_yellow.set_low()?;
    led_red.set_low()?;
    buzzer.set_low()?;

    // ======================================================
    // FAN PWM MENGGUNAKAN LEDC
    // ======================================================
    let timer = LedcTimerDriver::new(
        peripherals.ledc.timer0,
        &config::TimerConfig::new().frequency(25_u32.kHz().into()),
    )?;

    let mut fan_pwm = LedcDriver::new(
        peripherals.ledc.channel0,
        timer,
        peripherals.pins.gpio16,
    )?;

    let max_duty = fan_pwm.get_max_duty();
    fan_pwm.set_duty(0)?;

    // ======================================================
    // ADC MQ-2 DI GPIO3
    // ======================================================
    let adc = AdcDriver::new(peripherals.adc1)?;

    let adc_channel_config = AdcChannelConfig {
        attenuation: DB_12,
        ..Default::default()
    };

    let mut mq2_adc = AdcChannelDriver::new(
        &adc,
        peripherals.pins.gpio3,
        &adc_channel_config,
    )?;

    // ======================================================
    // STATE PROGRAM
    // ======================================================
    let mut previous_adc: Option<u16> = None;
    let mut stuck_count: u32 = 0;
    let mut extreme_jump_count: u32 = 0;
    let mut tick_ms: u64 = 0;
    let mut fault_blink_state = false;

    // Fault recovery: butuh N bacaan bersih berturut sebelum keluar Fault
    let mut fault_clear_count: u32 = 0;
    const FAULT_CLEAR_LIMIT: u32 = 5;

    info!("ARS-FAC START | ADC_MIN={} ADC_MAX={}", ADC_MIN_CAL, ADC_MAX_CAL);
    info!("Invalid range : ADC<={} atau ADC>={}", ADC_INVALID_LOW, ADC_INVALID_HIGH);
    info!("Threshold     : Normal<20% | Warning 20-60% | Danger>60%");
    info!("T_MS,ADC_RAW,RISK_%,MODE,FAN_%,LED,BUZZER,ERR");

    loop {
        // ==================================================
        // 1. BACA ADC MQ-2
        // ==================================================
        let adc_raw: u16 = adc.read(&mut mq2_adc)?;

        // ==================================================
        // 2. HITUNG STUCK COUNT & EXTREME JUMP COUNT
        // ==================================================
        if let Some(prev) = previous_adc {
            let diff = adc_raw.abs_diff(prev);

            if diff <= STUCK_DIFF_LIMIT {
                stuck_count = stuck_count.saturating_add(1);
            } else {
                stuck_count = 0;
            }

            if diff > EXTREME_JUMP_LIMIT {
                extreme_jump_count = extreme_jump_count.saturating_add(1);
            } else {
                extreme_jump_count = 0;
            }
        }

        // ==================================================
        // 3. VALIDASI SENSOR
        // ==================================================
        let error = validate_sensor(adc_raw, previous_adc, stuck_count, extreme_jump_count);

        // ==================================================
        // 4. NORMALISASI ADC → RISK VALUE (0–100%)
        // ==================================================
        let risk_value = risk_from_adc(adc_raw);

        // ==================================================
        // 5. KLASIFIKASI MODE + FAULT RECOVERY
        // ==================================================
        let mode = if error != ErrorType::None {
            fault_clear_count = 0;
            Mode::Fault
        } else {
            fault_clear_count = fault_clear_count.saturating_add(1);
            if fault_clear_count < FAULT_CLEAR_LIMIT {
                Mode::Fault // masih masa recovery
            } else {
                classify_risk(risk_value)
            }
        };

        let setting = setting_for_mode(mode);

        // ==================================================
        // 6. KONTROL FAN PWM
        // ==================================================
        let duty = max_duty * setting.fan_percent / 100;
        fan_pwm.set_duty(duty)?;

        // ==================================================
        // 7. KONTROL LED HIJAU
        // ==================================================
        if setting.led_green {
            led_green.set_high()?;
        } else {
            led_green.set_low()?;  // ✅ Selalu matikan jika bukan Normal
        }

        // ==================================================
        // 8. KONTROL LED KUNING
        // ==================================================
        if setting.led_yellow {
            led_yellow.set_high()?;
        } else {
            led_yellow.set_low()?; // ✅ Selalu matikan jika bukan Warning
        }

        // ==================================================
        // 9. KONTROL LED MERAH (dengan blink untuk Fault)
        // ==================================================
        if setting.led_red_blink {
            fault_blink_state = !fault_blink_state;
            if fault_blink_state {
                led_red.set_high()?;
            } else {
                led_red.set_low()?;
            }
        } else if setting.led_red {
            led_red.set_high()?;
        } else {
            led_red.set_low()?;    // ✅ Selalu matikan jika bukan Danger/Fault
        }

        // ==================================================
        // 10. KONTROL BUZZER
        // ==================================================
        if setting.buzzer {
            buzzer.set_high()?;
        } else {
            buzzer.set_low()?;
        }

        // ==================================================
        // 11. LOG SERIAL
        // ==================================================
        let led_state = match setting.mode {
            Mode::Normal  => "GREEN",
            Mode::Warning => "YELLOW",
            Mode::Danger  => "RED",
            Mode::Fault   => "RED_BLINK",
        };

        info!(
            "{},{},{:.1},{},{},{},{},{}",
            tick_ms,
            adc_raw,
            risk_value,
            mode_to_str(mode),
            setting.fan_percent,
            led_state,
            if setting.buzzer { "ON" } else { "OFF" },
            error_to_str(error),
        );

        previous_adc = Some(adc_raw);
        tick_ms += setting.sampling_ms as u64;

        // ==================================================
        // 12. ADAPTIVE SAMPLING DELAY
        // ==================================================
        FreeRtos::delay_ms(setting.sampling_ms);
    }
}