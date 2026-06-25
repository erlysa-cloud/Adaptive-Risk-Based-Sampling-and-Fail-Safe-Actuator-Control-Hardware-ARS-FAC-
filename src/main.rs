use esp_idf_svc::hal::adc::attenuation::DB_12;
use esp_idf_svc::hal::adc::oneshot::config::AdcChannelConfig;
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::ledc::{config, LedcDriver, LedcTimerDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::*;

// ======================================================
// KONFIGURASI PIN SESUAI WIRING HARDWARE KAMU
// ======================================================
// MQ-2 AO lewat pembagi tegangan 20k + 10k -> GPIO1
// LED hijau  -> GPIO12
// LED kuning -> GPIO13
// LED merah  -> GPIO14
// Buzzer     -> GPIO15
// Fan PWM    -> GPIO16 via MOSFET driver XY-MOS

// ======================================================
// KALIBRASI ADC MQ-2
// ======================================================
// Karena AO MQ-2 sudah diturunkan oleh pembagi tegangan,
// nilai ADC mungkin tidak sampai 4095.
// Untuk awal hardware, ADC_MAX_CAL dibuat 2200.
// Nanti setelah serial monitor terlihat, angka ini bisa dikalibrasi.
const ADC_MIN_CAL: u16 = 100;
const ADC_MAX_CAL: u16 = 2500;

// ======================================================
// PARAMETER VALIDASI SENSOR
// ======================================================
const ADC_INVALID_HIGH: u16 = 4090;
const EXTREME_JUMP_LIMIT: u16 = 800;
const STUCK_DIFF_LIMIT: u16 = 2;
const STUCK_COUNT_LIMIT: u32 = 300;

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
    if risk_value < 15.0 {       // NORMAL: ADC < ~475
        Mode::Normal
    } else if risk_value < 40.0 { // WARNING: ADC 475–1100
        Mode::Warning
    } else {
        Mode::Danger              // DANGER: ADC > 1100
    }
}

fn setting_for_mode(mode: Mode) -> ActuatorSetting {
    match mode {
        Mode::Normal => ActuatorSetting {
            mode,
            sampling_ms: 2000,
            fan_percent: 20,
            led_green: true,
            led_yellow: false,
            led_red: false,
            led_red_blink: false,
            buzzer: false,
        },
        Mode::Warning => ActuatorSetting {
            mode,
            sampling_ms: 1000,
            fan_percent: 60,
            led_green: false,
            led_yellow: true,
            led_red: false,
            led_red_blink: false,
            buzzer: false,
        },
        Mode::Danger => ActuatorSetting {
            mode,
            sampling_ms: 500,
            fan_percent: 100,
            led_green: false,
            led_yellow: false,
            led_red: true,
            led_red_blink: false,
            buzzer: true,
        },
        Mode::Fault => ActuatorSetting {
            mode,
            sampling_ms: 100,
            fan_percent: 100,
            led_green: false,
            led_yellow: false,
            led_red: true,
            led_red_blink: true,
            buzzer: true,
        },
    }
}

fn validate_sensor(
    adc_raw: u16,
    previous_adc: Option<u16>,
    stuck_count: u32,
) -> ErrorType {
    // Jika ADC terlalu rendah, kemungkinan sensor/AO lepas.
    // Jika ADC terlalu tinggi, kemungkinan divider salah atau pin ADC bermasalah.
    if adc_raw >= ADC_INVALID_HIGH {
        return ErrorType::SensorInvalid;
    }

    if let Some(prev) = previous_adc {
        let diff = adc_raw.abs_diff(prev);

        // Perubahan terlalu besar dalam 1 siklus dianggap extreme jump.
        if diff > EXTREME_JUMP_LIMIT {
            return ErrorType::ExtremeJump;
        }

        // Nilai terlalu stabil dalam waktu lama dianggap sensor stuck.
        if stuck_count >= STUCK_COUNT_LIMIT {
            return ErrorType::SensorStuck;
        }
    }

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
    // Patch wajib untuk ESP-IDF Rust.
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;

    // ======================================================
    // GPIO OUTPUT
    // ======================================================
    let mut led_green = PinDriver::output(peripherals.pins.gpio12)?;
    let mut led_yellow = PinDriver::output(peripherals.pins.gpio13)?;
    let mut led_red = PinDriver::output(peripherals.pins.gpio14)?;
    let mut buzzer = PinDriver::output(peripherals.pins.gpio15)?;

    // Semua output OFF saat start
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
    // ADC MQ-2 DI GPIO1
    // ======================================================
    let adc = AdcDriver::new(peripherals.adc1)?;

    let adc_channel_config = AdcChannelConfig {
        attenuation: DB_12,
        ..Default::default()
    };

    let mut mq2_adc = AdcChannelDriver::new(
        &adc,
        peripherals.pins.gpio1,
        &adc_channel_config,
    )?;

    // ======================================================
    // STATE PROGRAM
    // ======================================================
    let mut previous_adc: Option<u16> = None;
    let mut stuck_count: u32 = 0;
    let mut tick_ms: u64 = 0;
    let mut fault_blink_state = false;

    println!("ARS-FAC ESP32-S3 + Rust Hardware Plant Start");
    println!("Wiring:");
    println!("MQ-2 ADC=GPIO1");
    println!("LED_GREEN=GPIO12");
    println!("LED_YELLOW=GPIO13");
    println!("LED_RED=GPIO14");
    println!("BUZZER=GPIO15");
    println!("FAN_PWM=GPIO16");
    println!("T_MS,ADC_RAW,RISK_VALUE,MODE,INTERVAL_MS,FAN_PWM,LED,BUZZER,ERR");

    loop {
        // ==================================================
        // 1. BACA ADC MQ-2
        // ==================================================
        let adc_raw: u16 = adc.read(&mut mq2_adc)?;

        // ==================================================
        // 2. HITUNG STUCK COUNT
        // ==================================================
        if let Some(prev) = previous_adc {
            let diff = adc_raw.abs_diff(prev);

            if diff <= STUCK_DIFF_LIMIT {
                stuck_count += 1;
            } else {
                stuck_count = 0;
            }
        }

        // ==================================================
        // 3. VALIDASI SENSOR
        // ==================================================
        let error = validate_sensor(adc_raw, previous_adc, stuck_count);

        // ==================================================
        // 4. NORMALISASI ADC MENJADI RISK VALUE
        // ==================================================
        let risk_value = risk_from_adc(adc_raw);

        // ==================================================
        // 5. KLASIFIKASI MODE
        // ==================================================
        let mode = if error != ErrorType::None {
            Mode::Fault
        } else {
            classify_risk(risk_value)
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
            led_green.set_low()?;
        }

        // ==================================================
        // 8. KONTROL LED KUNING
        // ==================================================
        if setting.led_yellow {
            led_yellow.set_high()?;
        } else {
            led_yellow.set_low()?;
        }

        // ==================================================
        // 9. KONTROL LED MERAH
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
            led_red.set_low()?;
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
            Mode::Normal => "GREEN",
            Mode::Warning => "YELLOW",
            Mode::Danger => "RED",
            Mode::Fault => "RED_BLINK",
        };

        let buzzer_state = if setting.buzzer { "ON" } else { "OFF" };

        println!(
            "{},{},{:.2},{},{},{},{},{},{}",
            tick_ms,
            adc_raw,
            risk_value,
            mode_to_str(setting.mode),
            setting.sampling_ms,
            setting.fan_percent,
            led_state,
            buzzer_state,
            error_to_str(error)
        );

        previous_adc = Some(adc_raw);
        tick_ms += setting.sampling_ms as u64;

        // ==================================================
        // 12. ADAPTIVE SAMPLING DELAY
        // ==================================================
        FreeRtos::delay_ms(setting.sampling_ms);
    }
}