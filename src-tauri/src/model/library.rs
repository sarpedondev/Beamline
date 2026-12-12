use super::fixture::{
    ChannelRole, ChannelSpec, ColorWheelSlot, DimmerStrobeSpec, FIXTURE_SCHEMA_VERSION,
    FixtureMode, FixtureProfile, FixtureType, PhysicalSpec, ShutterRange,
};

fn ch(name: &str, role: ChannelRole, offset: u16, default_value: u8) -> ChannelSpec {
    ChannelSpec {
        name: name.to_string(),
        role,
        offset,
        fine_offset: None,
        segment: 0,
        default_value,
        inverted: false,
        color_wheel_slots: vec![],
        shutter_range: None,
        dimmer_strobe: None,
    }
}

fn ch16(
    name: &str,
    role: ChannelRole,
    offset: u16,
    fine_offset: u16,
    default_value: u8,
) -> ChannelSpec {
    ChannelSpec {
        fine_offset: Some(fine_offset),
        ..ch(name, role, offset, default_value)
    }
}

/// All built-in real-world fixture profiles researched from official manuals & OFL.
pub fn builtin_fixtures() -> Vec<FixtureProfile> {
    vec![
        eurolite_led_tmh_6(),
        purelight_muvy_spot_one(),
        laserworld_el_230rgb_mk2(),
        eurolite_led_bc_6(),
        lightmaxx_led_nano_par_12x1w(),
        vymaksras_led_par_generic(),
    ]
}

/// 1. lightmaXX LED NANO PAR black 12x1W LED RGBW (LIG0013274-000)
/// Source: Official Music Store Manual & Open Fixture Library
pub fn lightmaxx_led_nano_par_12x1w() -> FixtureProfile {
    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "lightmaxx-led-nano-par-12x1w".to_string(),
        name: "LED NANO PAR 12x1W RGBW".to_string(),
        manufacturer: "lightmaXX".to_string(),
        fixture_type: FixtureType::StaticLight,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 0.0,
            tilt_range_deg: 0.0,
            pan_speed_deg_per_sec: 0.0,
            tilt_speed_deg_per_sec: 0.0,
            beam_angle_min_deg: 25.0,
            beam_angle_max_deg: 25.0,
            max_lumens: 1200.0,
        },
        modes: vec![FixtureMode {
            name: "8ch RGBW".to_string(),
            channel_count: 8,
            channels: vec![
                // Ch 1 must stay 0..10 for manual RGBW DMX control
                ch("Mode (0=DMX)", ChannelRole::Control, 0, 0),
                ch("Color / Program", ChannelRole::Control, 1, 0),
                ch("Program Speed", ChannelRole::Speed, 2, 0),
                ch("Dimmer", ChannelRole::Dimmer, 3, 0),
                ch("Red", ChannelRole::Red, 4, 255),
                ch("Green", ChannelRole::Green, 5, 255),
                ch("Blue", ChannelRole::Blue, 6, 255),
                ch("White", ChannelRole::White, 7, 0),
            ],
        }],
        ofl_source: Some("lightmaxx/led-nano-par-rgbw".to_string()),
        notes: Some(
            "LIG0013274-000 · 12x1W RGBW, 25° Abstrahlwinkel, 1020 Lux @ 1m. Ch 1 bleibt auf 0 (DMX-Modus)."
                .to_string(),
        ),
    }
}

/// 2. Eurolite LED BC-6 Strahleneffekt DMX (Art. 51918806)
/// Source: Steinigke Showtechnic Manual Doc 00077416 v1.5
pub fn eurolite_led_bc_6() -> FixtureProfile {
    let mut strobe = ch("Strobe / Blink", ChannelRole::ShutterStrobe, 5, 0);
    strobe.shutter_range = Some(ShutterRange {
        closed_value: 0,
        open_value: 0,
        strobe_start: 64,
        strobe_end: 191,
        strobe_min_hz: 1.0,
        strobe_max_hz: 15.0,
        has_closed_state: false,
    });

    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "eurolite-led-bc-6".to_string(),
        name: "LED BC-6 Beam Effect".to_string(),
        manufacturer: "Eurolite".to_string(),
        fixture_type: FixtureType::BeamEffect,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 0.0,
            tilt_range_deg: 0.0,
            pan_speed_deg_per_sec: 0.0,
            tilt_speed_deg_per_sec: 0.0,
            beam_angle_min_deg: 180.0,
            beam_angle_max_deg: 180.0,
            max_lumens: 1500.0,
        },
        modes: vec![FixtureMode {
            name: "9ch DMX".to_string(),
            channel_count: 9,
            channels: vec![
                // Ch 1: 192..255 enables DMX mode (0..63 = Off!)
                ch("Mode (224=DMX)", ChannelRole::Control, 0, 224),
                ch("Red (RR)", ChannelRole::Red, 1, 0),
                ch("Green (GY)", ChannelRole::Green, 2, 0),
                ch("Blue (BW)", ChannelRole::Blue, 3, 0),
                ch("LED Macros", ChannelRole::Control, 4, 0),
                strobe,
                ch("Color Fade", ChannelRole::Control, 6, 0),
                // Ch 8: 96..255 activates stepper motor rotation
                ch("Motor On/Off", ChannelRole::Motor, 7, 160),
                ch("Motor Speed", ChannelRole::Speed, 8, 90),
            ],
        }],
        ofl_source: None,
        notes: Some(
            "Art. 51918806 · 6x1W LEDs (R/R/G/B/A/W), 180° Kuppel, 0–50 RPM. Ch 1 = 224 (DMX-Modus aktiv). Kein eigener Dimmer-Kanal → RGB wird skaliert."
                .to_string(),
        ),
    }
}

/// 3. Eurolite LED TMH-6 Moving-Head Spot (Art. 51785962)
/// Source: Steinigke Showtechnic Manual Doc 00057930 v2.0
pub fn eurolite_led_tmh_6() -> FixtureProfile {
    let tmh6_dimmer_strobe = |offset: u16| {
        let mut c = ch("Dimmer / Strobe", ChannelRole::DimmerStrobeCombo, offset, 0);
        c.dimmer_strobe = Some(DimmerStrobeSpec {
            closed_end: 7,
            dimmer_start: 8,
            dimmer_end: 134,
            // Manual: 8..134 = Dimmer 100% -> 0% (inverted!)
            dimmer_inverted: true,
            strobe_start: 135,
            strobe_end: 239,
            strobe_min_hz: 1.0,
            strobe_max_hz: 10.0,
            open_start: 240,
        });
        c
    };

    let tmh6_color_macros = |offset: u16| {
        let mut c = ch("Color Macros", ChannelRole::ColorWheel, offset, 0);
        c.color_wheel_slots = vec![
            ColorWheelSlot { name: "White".into(), dmx_start: 8, dmx_end: 21, rgb: [255, 255, 255] },
            ColorWheelSlot { name: "Red".into(), dmx_start: 22, dmx_end: 35, rgb: [255, 0, 0] },
            ColorWheelSlot { name: "Green".into(), dmx_start: 36, dmx_end: 49, rgb: [0, 255, 0] },
            ColorWheelSlot { name: "Blue".into(), dmx_start: 50, dmx_end: 63, rgb: [0, 0, 255] },
            ColorWheelSlot { name: "Cyan".into(), dmx_start: 64, dmx_end: 77, rgb: [0, 255, 255] },
            ColorWheelSlot { name: "Magenta".into(), dmx_start: 78, dmx_end: 91, rgb: [255, 0, 255] },
            ColorWheelSlot { name: "Yellow".into(), dmx_start: 92, dmx_end: 105, rgb: [255, 255, 0] },
            ColorWheelSlot { name: "Purple".into(), dmx_start: 106, dmx_end: 119, rgb: [140, 0, 255] },
            ColorWheelSlot { name: "Orange".into(), dmx_start: 120, dmx_end: 133, rgb: [255, 128, 0] },
            ColorWheelSlot { name: "Pink".into(), dmx_start: 148, dmx_end: 161, rgb: [255, 80, 180] },
        ];
        c
    };

    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "eurolite-led-tmh-6".to_string(),
        name: "LED TMH-6 Spot".to_string(),
        manufacturer: "Eurolite".to_string(),
        fixture_type: FixtureType::MovingHead,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 540.0,
            tilt_range_deg: 270.0,
            // Pan/Tilt °/s not published in manual — realistic default, editable in Patch tab
            pan_speed_deg_per_sec: 300.0,
            tilt_speed_deg_per_sec: 220.0,
            beam_angle_min_deg: 11.0,
            beam_angle_max_deg: 11.0,
            max_lumens: 4500.0,
        },
        modes: vec![
            FixtureMode {
                name: "13ch 16-bit".to_string(),
                channel_count: 13,
                channels: vec![
                    ch16("Pan", ChannelRole::Pan, 0, 1, 128),
                    ch16("Tilt", ChannelRole::Tilt, 2, 3, 128),
                    ch("Pan/Tilt Speed", ChannelRole::Speed, 4, 0),
                    tmh6_dimmer_strobe(5),
                    ch("Red", ChannelRole::Red, 6, 255),
                    ch("Green", ChannelRole::Green, 7, 255),
                    ch("Blue", ChannelRole::Blue, 8, 255),
                    ch("Color Macros", ChannelRole::Control, 9, 0),
                    ch("RGB Speed", ChannelRole::Speed, 10, 0),
                    ch("Motion Macros", ChannelRole::Control, 11, 0),
                    ch("Gobos", ChannelRole::Gobo, 12, 0),
                ],
            },
            FixtureMode {
                name: "5ch Basic".to_string(),
                channel_count: 5,
                channels: vec![
                    ch("Pan", ChannelRole::Pan, 0, 128),
                    ch("Tilt", ChannelRole::Tilt, 1, 128),
                    tmh6_dimmer_strobe(2),
                    tmh6_color_macros(3),
                    ch("Gobos", ChannelRole::Gobo, 4, 0),
                ],
            },
        ],
        ofl_source: None,
        notes: Some(
            "Art. 51785962 · 15W RGB TCL LED, 11° Spot, 540°/270°, 9 Gobos. Besonderheit: Ch 6 Dimmer 8–134 ist invertiert (100%→0%). Pan/Tilt-Speed (°/s) geschätzt."
                .to_string(),
        ),
    }
}

/// 4. PURElight MUVY SpotOne (LIG0016704-000)
/// Source: Music Store Manual Rev. 05/2022 (10ch/12ch) & Rev. 12/2019 (9ch/11ch)
pub fn purelight_muvy_spot_one() -> FixtureProfile {
    let color_wheel = |offset: u16| {
        let mut c = ch("Color Wheel", ChannelRole::ColorWheel, offset, 0);
        c.color_wheel_slots = vec![
            ColorWheelSlot { name: "White (Open)".into(), dmx_start: 0, dmx_end: 8, rgb: [255, 255, 255] },
            ColorWheelSlot { name: "Red".into(), dmx_start: 9, dmx_end: 19, rgb: [255, 18, 18] },
            ColorWheelSlot { name: "Yellow".into(), dmx_start: 20, dmx_end: 29, rgb: [255, 225, 0] },
            ColorWheelSlot { name: "Blue".into(), dmx_start: 30, dmx_end: 39, rgb: [20, 75, 255] },
            ColorWheelSlot { name: "Green".into(), dmx_start: 40, dmx_end: 49, rgb: [20, 235, 65] },
            ColorWheelSlot { name: "Orange".into(), dmx_start: 50, dmx_end: 59, rgb: [255, 110, 0] },
            ColorWheelSlot { name: "Pink / Purple".into(), dmx_start: 60, dmx_end: 69, rgb: [255, 40, 185] },
            ColorWheelSlot { name: "Cyan".into(), dmx_start: 70, dmx_end: 79, rgb: [0, 225, 255] },
        ];
        c
    };

    let shutter = |offset: u16| {
        let mut c = ch("Shutter / Strobe", ChannelRole::ShutterStrobe, offset, 0);
        c.shutter_range = Some(ShutterRange {
            closed_value: 0,
            open_value: 0,
            strobe_start: 10,
            strobe_end: 249,
            strobe_min_hz: 1.0,
            strobe_max_hz: 20.0,
            has_closed_state: false,
        });
        c
    };

    let channels_11 = || {
        vec![
            ch16("Pan", ChannelRole::Pan, 0, 1, 128),
            ch16("Tilt", ChannelRole::Tilt, 2, 3, 128),
            color_wheel(4),
            ch("Gobo Wheel", ChannelRole::Gobo, 5, 0),
            shutter(6),
            ch("Dimmer", ChannelRole::Dimmer, 7, 0),
            ch("Pan/Tilt Speed", ChannelRole::Speed, 8, 0),
            ch("Macro / Auto", ChannelRole::Control, 9, 0),
            ch("Auto / Reset", ChannelRole::Control, 10, 0),
        ]
    };

    let channels_9 = || {
        vec![
            ch("Pan", ChannelRole::Pan, 0, 128),
            ch("Tilt", ChannelRole::Tilt, 1, 128),
            color_wheel(2),
            ch("Gobo Wheel", ChannelRole::Gobo, 3, 0),
            shutter(4),
            ch("Dimmer", ChannelRole::Dimmer, 5, 0),
            ch("Pan/Tilt Speed", ChannelRole::Speed, 6, 0),
            ch("Macro / Auto", ChannelRole::Control, 7, 0),
            ch("Auto / Reset", ChannelRole::Control, 8, 0),
        ]
    };

    let mut channels_12 = channels_11();
    channels_12.push(ch("Unused", ChannelRole::Generic, 11, 0));

    let mut channels_10 = channels_9();
    channels_10.push(ch("Unused", ChannelRole::Generic, 9, 0));

    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "purelight-muvy-spot-one".to_string(),
        name: "MUVY SpotOne".to_string(),
        manufacturer: "PURElight".to_string(),
        fixture_type: FixtureType::MovingHead,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 540.0,
            tilt_range_deg: 230.0,
            // Pan/Tilt °/s not published in manual — realistic default, editable in Patch tab
            pan_speed_deg_per_sec: 340.0,
            tilt_speed_deg_per_sec: 240.0,
            beam_angle_min_deg: 13.0,
            beam_angle_max_deg: 13.0,
            max_lumens: 7500.0,
        },
        modes: vec![
            FixtureMode {
                name: "12ch 16-bit (2022)".to_string(),
                channel_count: 12,
                channels: channels_12,
            },
            FixtureMode {
                name: "11ch 16-bit (2019)".to_string(),
                channel_count: 11,
                channels: channels_11(),
            },
            FixtureMode {
                name: "10ch 8-bit (2022)".to_string(),
                channel_count: 10,
                channels: channels_10,
            },
            FixtureMode {
                name: "9ch 8-bit (2019)".to_string(),
                channel_count: 9,
                channels: channels_9(),
            },
        ],
        ofl_source: None,
        notes: Some(
            "LIG0016704-000 · 30/35W CREE White LED, 13° Spot, 540°/230°, 7-Farb-Rad + 7 Gobos. Je nach Firmware im Menü (CHnd) 11ch oder 12ch wählen."
                .to_string(),
        ),
    }
}

/// 5. Laserworld EL-230RGB MK2 (EAN 7640144991630, 2021+)
/// Source: Laserworld Official Manual (9ch) + Community OFL Color Mapping (EL-400RGB MK2 sister model)
pub fn laserworld_el_230rgb_mk2() -> FixtureProfile {
    let mut color = ch("Color", ChannelRole::ColorWheel, 7, 2);
    // Reference breakpoints from sister model EL-400RGB MK2 (Laserworld does not publish exact Ch 8 ranges)
    color.color_wheel_slots = vec![
        ColorWheelSlot { name: "White".into(), dmx_start: 2, dmx_end: 3, rgb: [255, 255, 255] },
        ColorWheelSlot { name: "Magenta".into(), dmx_start: 4, dmx_end: 5, rgb: [255, 0, 255] },
        ColorWheelSlot { name: "Cyan".into(), dmx_start: 6, dmx_end: 7, rgb: [0, 255, 255] },
        ColorWheelSlot { name: "Yellow".into(), dmx_start: 8, dmx_end: 9, rgb: [255, 255, 0] },
        ColorWheelSlot { name: "Blue".into(), dmx_start: 10, dmx_end: 11, rgb: [0, 80, 255] },
        ColorWheelSlot { name: "Red".into(), dmx_start: 12, dmx_end: 13, rgb: [255, 0, 0] },
        ColorWheelSlot { name: "Green".into(), dmx_start: 14, dmx_end: 15, rgb: [0, 255, 40] },
    ];

    let mut zoom = ch("Zoom / Size", ChannelRole::Zoom, 6, 75);
    zoom.inverted = true;

    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "laserworld-el-230rgb-mk2".to_string(),
        name: "EL-230RGB MK2".to_string(),
        manufacturer: "Laserworld".to_string(),
        fixture_type: FixtureType::Laser,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 30.0,
            tilt_range_deg: 30.0,
            pan_speed_deg_per_sec: 1800.0,
            tilt_speed_deg_per_sec: 1800.0,
            beam_angle_min_deg: 8.0,
            beam_angle_max_deg: 30.0,
            max_lumens: 6000.0,
        },
        modes: vec![FixtureMode {
            name: "9ch DMX (MK2)".to_string(),
            channel_count: 9,
            channels: vec![
                // Ch 1: 0..49 = Laser Off, 150..199 = Static DMX, 200..255 = Dynamic DMX
                ch("Laser Mode", ChannelRole::LaserMode, 0, 0),
                ch("Pattern Select", ChannelRole::Gobo, 1, 24),
                ch("X-Axis Position", ChannelRole::Pan, 2, 128),
                ch("Y-Axis Position", ChannelRole::Tilt, 3, 128),
                ch("Scan Speed", ChannelRole::Speed, 4, 140),
                ch("Pattern Speed", ChannelRole::Speed, 5, 96),
                zoom,
                color,
                ch("Color Segment", ChannelRole::Control, 8, 0),
            ],
        }],
        ofl_source: Some("laserworld/el-400rgb-mk2-reference".to_string()),
        notes: Some(
            "230mW RGB (100mW R / 40mW G / 90mW B), max. 30° Scanwinkel, DIP 10 = OFF für DMX. Ch 8 Farb-Breakpoints stammen vom baugleichen EL-400RGB MK2 — am Gerät gegenprüfen."
                .to_string(),
        ),
    }
}

/// 6. Vymaksras LED PAR (Generic Amazon / China OEM Platform — 7ch/8ch/3ch/4ch modes)
pub fn vymaksras_led_par_generic() -> FixtureProfile {
    let oem_strobe = |offset: u16| {
        let mut c = ch("Strobe", ChannelRole::ShutterStrobe, offset, 0);
        c.shutter_range = Some(ShutterRange {
            closed_value: 0,
            open_value: 0,
            strobe_start: 8,
            strobe_end: 255,
            strobe_min_hz: 1.0,
            strobe_max_hz: 20.0,
            has_closed_state: false,
        });
        c
    };

    FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: "vymaksras-led-par-oem".to_string(),
        name: "LED PAR (OEM Platzhalter)".to_string(),
        manufacturer: "Vymaksras".to_string(),
        fixture_type: FixtureType::StaticLight,
        segment_count: 1,
        physical: PhysicalSpec {
            pan_range_deg: 0.0,
            tilt_range_deg: 0.0,
            pan_speed_deg_per_sec: 0.0,
            tilt_speed_deg_per_sec: 0.0,
            beam_angle_min_deg: 25.0,
            beam_angle_max_deg: 25.0,
            max_lumens: 2500.0,
        },
        modes: vec![
            FixtureMode {
                name: "7ch RGB (A001 OEM)".to_string(),
                channel_count: 7,
                channels: vec![
                    ch("Dimmer", ChannelRole::Dimmer, 0, 0),
                    ch("Red", ChannelRole::Red, 1, 255),
                    ch("Green", ChannelRole::Green, 2, 255),
                    ch("Blue", ChannelRole::Blue, 3, 255),
                    oem_strobe(4),
                    ch("Function / Mode", ChannelRole::Control, 5, 0),
                    ch("Program Speed", ChannelRole::Speed, 6, 0),
                ],
            },
            FixtureMode {
                name: "8ch RGBW (A001 OEM)".to_string(),
                channel_count: 8,
                channels: vec![
                    ch("Dimmer", ChannelRole::Dimmer, 0, 0),
                    ch("Red", ChannelRole::Red, 1, 255),
                    ch("Green", ChannelRole::Green, 2, 255),
                    ch("Blue", ChannelRole::Blue, 3, 255),
                    ch("White", ChannelRole::White, 4, 0),
                    oem_strobe(5),
                    ch("Function / Mode", ChannelRole::Control, 6, 0),
                    ch("Program Speed", ChannelRole::Speed, 7, 0),
                ],
            },
            FixtureMode {
                name: "3ch RGB (d001)".to_string(),
                channel_count: 3,
                channels: vec![
                    ch("Red", ChannelRole::Red, 0, 0),
                    ch("Green", ChannelRole::Green, 1, 0),
                    ch("Blue", ChannelRole::Blue, 2, 0),
                ],
            },
            FixtureMode {
                name: "4ch RGBW (d001)".to_string(),
                channel_count: 4,
                channels: vec![
                    ch("Red", ChannelRole::Red, 0, 0),
                    ch("Green", ChannelRole::Green, 1, 0),
                    ch("Blue", ChannelRole::Blue, 2, 0),
                    ch("White", ChannelRole::White, 3, 0),
                ],
            },
        ],
        ofl_source: None,
        notes: Some(
            "Kein offizielles Datenblatt unter 'Vymaksras' gefunden. Enthält die 4 gängigsten China-OEM-Modi (7ch/8ch/3ch/4ch) zum direkten Testen."
                .to_string(),
        ),
    }
}
