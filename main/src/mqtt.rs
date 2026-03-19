use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use esp_idf_svc::{
    mqtt::client::{EspMqttClient, EventPayload, MqttClientConfiguration, QoS},
    sys::EspError,
};

const TEMP_TOPIC_PREFIX: &str = "temperature";
const HUMIDITY_TOPIC_PREFIX: &str = "humidity";
const STATUS_TOPIC: &str = "temp_humidity/status";
const RSSI_TOPIC: &str = "temp_humidity/rssi";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub struct THMQTT<'a> {
    client: EspMqttClient<'a>,
    location_endpoint: &'a str,
    connected: Arc<AtomicBool>,
}

impl<'a> THMQTT<'a> {
    pub fn new(
        client_id: &str,
        mqtt_endpoint: &str,
        location_endpoint: &'a str,
        username: &str,
        password: &str,
    ) -> Result<Self, EspError> {
        let config = MqttClientConfiguration {
            client_id: Some(client_id),
            username: Some(username),
            password: Some(password),
            keep_alive_interval: Some(Duration::from_secs(30)),
            reconnect_timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        };

        let connected = Arc::new(AtomicBool::new(false));
        let needs_resubscribe = Arc::new(AtomicBool::new(false));
        let connected_flag = connected.clone();
        let resubscribe_flag = needs_resubscribe.clone();

        let (client, mut connection) = EspMqttClient::new(mqtt_endpoint, &config)?;

        // The connection thread drives the MQTT state machine; it must be
        // running before we can subscribe or publish.
        std::thread::spawn(move || {
            while let Ok(event) = connection.next() {
                match event.payload() {
                    EventPayload::Connected(_) => {
                        log::info!("MQTT connected");
                        connected_flag.store(true, Ordering::Relaxed);
                        resubscribe_flag.store(true, Ordering::Relaxed);
                    }
                    EventPayload::Disconnected => {
                        log::warn!("MQTT disconnected");
                        connected_flag.store(false, Ordering::Relaxed);
                    }
                    EventPayload::Error(e) => {
                        log::error!("MQTT error: {:?}", e);
                    }
                    _ => {}
                }
            }
            log::error!("MQTT connection thread exiting unexpectedly");
            connected_flag.store(false, Ordering::Relaxed);
        });

        // Wait for the broker connection before returning.
        let deadline = std::time::Instant::now() + CONNECT_TIMEOUT;
        loop {
            if connected.load(Ordering::Relaxed) {
                break;
            }
            if std::time::Instant::now() > deadline {
                log::error!("MQTT connection timed out");
                return Err(EspError::from_infallible::<
                    { esp_idf_svc::sys::ESP_ERR_TIMEOUT },
                >());
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        Ok(Self {
            client,
            location_endpoint,
            connected,
        })
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn publish_status(&mut self) -> Result<u32, EspError> {
        self.client
            .publish(STATUS_TOPIC, QoS::AtMostOnce, false, b"online")
    }

    pub fn publish_rssi(&mut self, rssi: i8) -> Result<u32, EspError> {
        self.client.publish(
            RSSI_TOPIC,
            QoS::AtMostOnce,
            false,
            rssi.to_string().as_bytes(),
        )
    }

    fn publish_f32(&mut self, prefix: &str, value: f32) -> Result<u32, EspError> {
        let topic = format!("{}/{}", prefix, self.location_endpoint);
        self.client
            .publish(&topic, QoS::AtMostOnce, false, value.to_string().as_bytes())
    }

    pub fn publish_fahrenheit(&mut self, fahrenheit: f32) -> Result<u32, EspError> {
        self.publish_f32(TEMP_TOPIC_PREFIX, fahrenheit)
    }

    pub fn publish_relative_humidity(&mut self, relative_humidity: f32) -> Result<u32, EspError> {
        self.publish_f32(HUMIDITY_TOPIC_PREFIX, relative_humidity)
    }
}
