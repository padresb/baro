# Weather Log for VioletOS

Open the app to see 48 hours of pressure readings, the three-hour change and a short local outlook. Tap **Add field entry** to set sea-level pressure in hPa, wind direction and sky conditions. The slider covers 870.0–1085.0 hPa. The four buttons adjust by 1 or 0.1 hPa. **History** shows dated readings in the phone's time zone.

<img src="pressure.png" width="270" alt="Falling pressure with a 48-hour dotted graph"> <img src="entry.png" width="270" alt="Manual pressure, wind and sky entry">

## Reading the graph

Bright dots mark observations. Smaller dots connect readings up to four hours apart. The circled point is the most recent visible sample. The arrow compares the latest reading to one three hours earlier. We interpolate between samples up to 90 minutes apart or use an observation within 15 minutes of the target. Without enough history the comparison stays blank.

A change of at least 1.6 hPa counts as rising or falling, and 3.6 hPa counts as fast. The offline [Zambretti calculation](https://github.com/sascommunities/iot-zambretti-weather-forcasting/blob/master/README.md) uses the Northern Hemisphere pressure and tendency formulas, rounds down, applies a wind correction and bounds the result to that tendency's table. East and west add one, southerly winds from SE through SW add two. Calm or variable winds have no adjustment. Sky is recorded for reference. The app withholds the outlook after three hours without an update.

This is a rough local estimate. Use official forecasts and alerts for safety decisions.

## Optional station data

Field notes work offline. Under **Source**, choose one of twelve US airport stations and tap **Sync station** for recent [NOAA Aviation Weather Center METARs](https://aviationweather.gov/data/api/). This is the only network action. It sends a station code and query parameters over HTTPS. Field notes stay on the device. No GPS or pressure sensor is needed.

The app requests up to 48 hours of reports at most once a minute. It uses the sea-level pressure remark (SLP) and skips reports without one. Station availability and reporting intervals vary. If a request fails, existing readings remain available. Each station and the field log have separate CSV files in `/data/baro/`, capped at 4,096 records per source. Columns store UTC seconds, tenths of hPa, wind and sky indices. The selected source is saved in `prefs`.

## Build and test

Place this repository at `apps/baro` in a Violet Agent Rust workspace. From the workspace root run

```sh
cargo test --offline -p baro
./build baro
```

The ten host tests cover storm scenarios, trend boundaries, irregular samples, storage, corrupted logs, year rollover, simulated SDK requests, station changes during sync, touch controls and rendering. Set `BARO_FRAMES` to an existing directory to capture host screens. The screenshots use synthetic observations. AArch64 packaging was checked locally. Live station responses and handset operation remain unverified.

Built by [@padresb](https://github.com/padresb) for [Immortal-Protocols/VioletOS#196](https://github.com/Immortal-Protocols/VioletOS/issues/196).
