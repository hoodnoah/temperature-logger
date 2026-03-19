mod mqtt;
mod wifi;

use mqtt::THMQTT;
use wifi::WifiHandler;

use esp_idf_svc::{
    hal::{
        delay::{Delay, FreeRtos},
        i2c::{I2cConfig, I2cDriver},
        peripherals::Peripherals,
        units::Hertz,
    },
    sys::EspError,
};

use dht20::Dht20;

const WIFI_SSID: &str = env!("WIFI_SSID");
const WIFI_PASSWORD: &str = env!("WIFI_PASSWORD");
const MQTT_ENDPOINT: &str = env!("MQTT_ENDPOINT");
const LOCATION: &str = env!("LOCATION");
const MQTT_USER: &str = env!("MQTT_USER");
const MQTT_PASS: &str = env!("MQTT_PASS");

const LOOP_DELAY_MS: u32 = 100;
const WIFI_CHECK_INTERVAL: u32 = 50;    // ~5 s
const SENSOR_PUBLISH_INTERVAL: u32 = 600; // ~60 s
const STATUS_PUBLISH_INTERVAL: u32 = 6000; // ~10 min

fn log_publish_result(name: &str, result: Result<u32, EspError>) {
    match result {
        Ok(_) => log::info!("Published {}", name),
        Err(e) => log::warn!("Failed to publish {}: {:?}", name, e),
    }
}

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take().unwrap();

    // WiFi
    log::info!("Connecting to WiFi SSID: {}", WIFI_SSID);
    let mut wifi = WifiHandler::new(peripherals.modem, WIFI_SSID, WIFI_PASSWORD)?;
    wifi.connect()?;
    log::info!("WiFi connected");

    // MQTT
    log::info!("Connecting to MQTT: {}", MQTT_ENDPOINT);
    let mut mqtt = THMQTT::new(
        "temperature_humidity",
        MQTT_ENDPOINT,
        LOCATION,
        MQTT_USER,
        MQTT_PASS,
    )?;
    log_publish_result("status", mqtt.publish_status());
    log::info!("MQTT ready");

    // Set up I2C
    let sda = peripherals.pins.gpio8;
    let scl = peripherals.pins.gpio9;
    let config = I2cConfig::new().baudrate(Hertz(400_000));
    let i2c = I2cDriver::new(peripherals.i2c0, sda, scl, &config)?;

    // Set up DHT20
    let mut sensor = Dht20::new(i2c);
    let mut delay = Delay::new_default();
    sensor
        .init(&mut delay)
        .map_err(|e| anyhow::anyhow!("DHT20 init failed: {:?}", e))?; // map the error to anyhow
    log::info!("DHT20 temperature and humidity sensor initialized.");

    let mut wifi_connected = true;
    let mut mqtt_connected = true;
    let mut loops_since_wifi_check = 0u32;
    let mut loops_since_reading = SENSOR_PUBLISH_INTERVAL;
    let mut loops_since_status = 0u32;

    log::info!("Entering main loop");

    loop {
        // --- Periodic WiFi health check ---
        if loops_since_wifi_check >= WIFI_CHECK_INTERVAL {
            match wifi.ensure_connected() {
                Ok(_) => {
                    if !wifi_connected {
                        log::info!("WiFi connection restored");
                    }
                    wifi_connected = true;
                }
                Err(e) => {
                    log::error!("WiFi check failed: {:?}", e);
                    wifi_connected = false;
                }
            }
            loops_since_wifi_check = 0;
        }

        let mqtt_now = mqtt.is_connected();
        if mqtt_connected && !mqtt_now {
            log::warn!("MQTT connection lost");
        } else if !mqtt_connected && mqtt_now {
            log::info!("MQTT connection restored");
        }
        mqtt_connected = mqtt_now;

        // Take, publish readings
        if loops_since_reading >= SENSOR_PUBLISH_INTERVAL {
            let reading_result = sensor.take_reading(&mut delay);

            match reading_result {
                Ok(reading) => {
                    mqtt.publish_fahrenheit(reading.temperature_fahrenheit())?;
                    mqtt.publish_relative_humidity(reading.humidity())?;
                }
                Err(e) => log::error!("Failed to read from DHT20: {:?}", e),
            }
            loops_since_reading = 0;
        }

        // --- Periodic status heartbeat ---
        if loops_since_status >= STATUS_PUBLISH_INTERVAL {
            log_publish_result("status", mqtt.publish_status());
            if let Ok(rssi) = wifi.rssi() {
                log_publish_result("rssi", mqtt.publish_rssi(rssi));
            }
            loops_since_status = 0;
        }

        loops_since_wifi_check += 1;
        loops_since_reading += 1;
        loops_since_status += 1;
        FreeRtos::delay_ms(LOOP_DELAY_MS);
    }
}
