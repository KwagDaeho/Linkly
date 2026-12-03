// C bridge to the Karabiner-DriverKit-VirtualHIDDevice client (public domain).
// One client, one virtual keyboard. Reports are posted asynchronously by the client.

#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>
#include <pqrs/karabiner/driverkit/virtual_hid_device_driver.hpp>
#include <pqrs/karabiner/driverkit/virtual_hid_device_service.hpp>

namespace {
namespace hid_report = pqrs::karabiner::driverkit::virtual_hid_device_driver::hid_report;
namespace service = pqrs::karabiner::driverkit::virtual_hid_device_service;

std::mutex mutex;
std::unique_ptr<service::client> client;
std::atomic<bool> keyboard_ready{false};
std::atomic<bool> driver_activated{false};
std::atomic<bool> driver_connected{false};
std::atomic<bool> version_mismatched{false};
std::once_flag dispatcher_once;

template <typename Report>
void post(const Report& report) {
  std::lock_guard<std::mutex> lock(mutex);
  if (client && keyboard_ready) {
    client->async_post_report(report);
  }
}
} // namespace

extern "C" {

void vhid_start(void) {
  std::call_once(dispatcher_once, [] {
    pqrs::dispatcher::extra::initialize_shared_dispatcher();
  });
  std::lock_guard<std::mutex> lock(mutex);
  if (client) {
    return;
  }
  client = std::make_unique<service::client>();
  auto* raw = client.get();
  raw->connected.connect([raw] {
    service::virtual_hid_keyboard_parameters parameters;
    parameters.set_country_code(pqrs::hid::country_code::us);
    raw->async_virtual_hid_keyboard_initialize(parameters);
  });
  raw->closed.connect([] { keyboard_ready = false; });
  raw->driver_activated.connect([](bool value) { driver_activated = value; });
  raw->driver_connected.connect([](bool value) { driver_connected = value; });
  raw->driver_version_mismatched.connect([](bool value) { version_mismatched = value; });
  raw->virtual_hid_keyboard_ready.connect([](bool value) { keyboard_ready = value; });
  raw->async_start();
}

void vhid_stop(void) {
  std::unique_ptr<service::client> old;
  {
    std::lock_guard<std::mutex> lock(mutex);
    keyboard_ready = false;
    old = std::move(client);
  }
  // Destroyed outside the lock: the destructor waits for the client's dispatcher work.
  old.reset();
}

bool vhid_keyboard_ready(void) { return keyboard_ready; }
bool vhid_driver_activated(void) { return driver_activated; }
bool vhid_driver_connected(void) { return driver_connected; }
bool vhid_version_mismatched(void) { return version_mismatched; }

/// Keyboard page state: modifier bits (usage 0xE0 + n → bit n) and other held usages.
void vhid_post_keyboard(uint8_t modifiers, const uint16_t* keys, size_t count) {
  hid_report::keyboard_input report;
  for (int bit = 0; bit < 8; ++bit) {
    if (modifiers & (1u << bit)) {
      report.modifiers.insert(static_cast<hid_report::modifier>(1u << bit));
    }
  }
  for (size_t i = 0; i < count; ++i) {
    report.keys.insert(keys[i]);
  }
  post(report);
}

void vhid_post_consumer(const uint16_t* keys, size_t count) {
  hid_report::consumer_input report;
  for (size_t i = 0; i < count; ++i) {
    report.keys.insert(keys[i]);
  }
  post(report);
}

/// Apple vendor top case page (0x00FF): fn / globe is usage 0x03.
void vhid_post_top_case(const uint16_t* keys, size_t count) {
  hid_report::apple_vendor_top_case_input report;
  for (size_t i = 0; i < count; ++i) {
    report.keys.insert(keys[i]);
  }
  post(report);
}

/// Apple vendor keyboard page (0xFF01): Mission Control 0x10, Launchpad 0x04 …
void vhid_post_apple_keyboard(const uint16_t* keys, size_t count) {
  hid_report::apple_vendor_keyboard_input report;
  for (size_t i = 0; i < count; ++i) {
    report.keys.insert(keys[i]);
  }
  post(report);
}

} // extern "C"
