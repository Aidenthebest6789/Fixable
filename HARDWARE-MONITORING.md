# Temperature and drive-health update

Apply this ZIP on top of the Security and Performance Update; it does not include or change your signing key, version, release scripts or installer.

- CPU/GPU/system temperature provider queries run independently from the slow inventory. CPU and GPU temperature history use the latest fresh measurements, sampled about every ten seconds. ACPI thermal zones are listed separately, not relabeled as CPU die measurements. Actual CPU die readings require an installed, reporting sensor provider, such as an existing LibreHardwareMonitor or OpenHardwareMonitor WMI provider. Fixable does not install kernel drivers or other monitoring software.
- Windows WDDM GPU telemetry is queried directly, with NVIDIA's installed tool and existing monitor sensor providers as fallbacks. Availability depends on the GPU and its driver.
- Drive health reads Windows disk health, storage reliability and SMART failure prediction plus direct read-only storage property requests. An NVMe SMART health log provides active critical warnings, composite temperature, available spare, percentage of endurance used and error counts when supported.
- Windows-reported Healthy, no failure predicted, and no active NVMe warning describe different evidence; none means 100% remaining health.
- Automatic disk queries run about every 45 seconds and stop while Fixable is minimized/hidden unless its optional overlay keeps monitoring active. A drive query is isolated and bounded in time; a bad driver can still prevent its readings.
- If data is restricted, wait for the automatic scan, then use Check drive health (admin). Windows requests permission for a short-lived, restricted read-only helper. The returned snapshot displays its own time; it is not a live temperature reading. No repair or setting change is performed.
- USB bridges, RAID controllers, VMs and some SATA/NVMe drivers may not expose physical SMART data. The interface says that explicitly instead of producing fake health scores. Drive model/number and serial identity are checked when both sources report them. No data is uploaded.
- Source review, frontend checks and policy tests do not validate actual Windows driver behavior. Run cargo test --locked, cargo run and test supported hardware before distributing. Preserve the private key and the configured security/update-public-key.txt from your prior update.
