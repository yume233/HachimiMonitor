# Third-Party Notices

HachimiMonitor's own source code (`src/`, `crates/hachimi-plugin-sdk/`, `examples/`, `locales/`) is licensed under the **MIT License** (see [LICENSE](LICENSE)).

The repository and release binaries also bundle the following unmodified third-party components, which remain subject to their respective original licenses:

---

## 1. PawnIO Driver Installer (`assets/pawnio/PawnIO_setup.exe`)

- **Author / Copyright**: Copyright (C) namazso (`<admin@namazso.eu>`)
- **Upstream Source**: https://github.com/namazso/PawnIO
- **Official Website**: https://pawnio.eu/
- **License**: GNU General Public License v2.0 or later (**GPL-2.0-or-later**) with the upstream IOCTL Special Exception
- **Redistribution Note**: Bundled unmodified as an official signed installer. HachimiMonitor communicates with PawnIO solely at runtime via the device IO control interface (`PawnIOLib.dll`).

Upstream license notice:

```text
PawnIO - Input-output driver
Copyright (C) 2026  namazso <admin@namazso.eu>

This program is free software; you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation; either version 2 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

Linking PawnIO statically or dynamically with other modules is making a
combined work based on PawnIO. Thus, the terms and conditions of the GNU
General Public License cover the whole combination.

In addition, as a special exception, the copyright holders of PawnIO give
you permission to combine PawnIO program with free software programs or
libraries that are released under the GNU LGPL and with independent modules
that communicate with PawnIO solely through the device IO control
interface. You may copy and distribute such a system following the terms of
the GNU GPL for PawnIO and the licenses of the other code concerned,
provided that you include the source code of that other code when and as
the GNU GPL requires distribution of source code.
```

Full text of the GNU General Public License v2.0: https://www.gnu.org/licenses/old-licenses/gpl-2.0.en.html

---

## 2. PawnIO Modules (`assets/pawnio/RyzenSMU.bin`, `AMDFamily17.bin`, `IntelMSR.bin`)

- **Author / Copyright**: Copyright (C) namazso and PawnIO.Modules contributors
- **Upstream Source**: https://github.com/namazso/PawnIO.Modules
- **License**: GNU Lesser General Public License v2.1 (**LGPL-2.1**)
- **Redistribution Note**: Bundled unmodified from official upstream `PawnIO.Modules` releases and loaded dynamically into the PawnIO driver at runtime for read-only CPU temperature and RAPL package power telemetry.

Full text of the GNU Lesser General Public License v2.1: https://www.gnu.org/licenses/old-licenses/lgpl-2.1.en.html

---

## 3. Core Rust Crate Dependencies

- **GPUI** (`gpui`): Apache-2.0 — https://github.com/zed-industries/zed
- **windows-rs** (`windows`): MIT OR Apache-2.0 — https://github.com/microsoft/windows-rs
- **serde / serde_json / toml / parking_lot / async-channel / tracing / libloading / directories**: MIT OR Apache-2.0 (see `Cargo.lock` for exact versions)
