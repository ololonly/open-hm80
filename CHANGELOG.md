# Changelog

## [0.11.1](https://github.com/ololonly/open-hm80/compare/v0.11.0...v0.11.1) (2026-12-15)


### Bug Fixes

* call the app open-hm80 in the window title and the tray ([726fcb3](https://github.com/ololonly/open-hm80/commit/726fcb391feb83ab2e43c80aa98afa7eb853d7e6))

## [0.11.0](https://github.com/ololonly/open-hm80/compare/v0.10.0...v0.11.0) (2026-12-12)


### Features

* write a small log file to the data folder ([dc5946f](https://github.com/ololonly/open-hm80/commit/dc5946f5270092ff03c81b8f10024bdd9fa93bca))


### Bug Fixes

* keep the core thread alive after a panic ([23a9875](https://github.com/ololonly/open-hm80/commit/23a9875a8e5f43e6011f8ab4336f0bc571d7a6c1))

## [0.10.0](https://github.com/ololonly/open-hm80/compare/v0.9.1...v0.10.0) (2026-12-10)


### Features

* give the tray an icon per state and a status line in its menu ([0cd39b3](https://github.com/ololonly/open-hm80/commit/0cd39b3591d80bd57a411c02d5012e559aafc40e))
* move update checks and the automatic updates setting to the tray menu ([664c668](https://github.com/ololonly/open-hm80/commit/664c6684e1f232938ac2150d579d26d62e9ffc86))
* redraw the app icon as the red Esc cap with the actuation line ([1735ca4](https://github.com/ololonly/open-hm80/commit/1735ca469fea045e40a90dfbc8d2e970810416b0))


### Bug Fixes

* paint the window dark before the page loads ([1465ed2](https://github.com/ololonly/open-hm80/commit/1465ed2c98469d5436904874cc0f47dd844dbda0))
* show the window only when its page has loaded ([8b83b31](https://github.com/ololonly/open-hm80/commit/8b83b31f59382c1de10c92d9213987bbb5e36dca))

## [0.9.1](https://github.com/ololonly/open-hm80/compare/v0.9.0...v0.9.1) (2026-12-10)


### Bug Fixes

* show the answer to a tray update check in the window ([898bf0b](https://github.com/ololonly/open-hm80/commit/898bf0bedd038b39ec2a02926d77845e79c0a6aa))

## [0.9.0](https://github.com/ololonly/open-hm80/compare/v0.8.0...v0.9.0) (2026-12-09)


### Features

* hide the sections until the pairing is confirmed ([7f5215a](https://github.com/ololonly/open-hm80/commit/7f5215ae80a56d1494e4cbd8c9b6b243bc5f7554))
* keep the automatic update check setting in settings.json ([57cfe9c](https://github.com/ololonly/open-hm80/commit/57cfe9ca8766dc52bb65ca0dc4606c998e8a0612))
* redo the Calibration and Screen inspectors ([06bd21d](https://github.com/ololonly/open-hm80/commit/06bd21d2540a3ce5548e6834139f85a5fa392f81))
* show the first connection as three steps ([9c09989](https://github.com/ololonly/open-hm80/commit/9c0998921d6c48f485f06e11b8351307b7200617))
* show update checks and the install prompt in the window ([8e126f2](https://github.com/ololonly/open-hm80/commit/8e126f2cd1cfef0cf573c61fa882fa265acfcea7))

## [0.8.0](https://github.com/ololonly/open-hm80/compare/v0.7.0...v0.8.0) (2026-12-09)


### Features

* redo the Keys, SOCD, Actuation and Lighting inspectors ([f411b57](https://github.com/ololonly/open-hm80/commit/f411b570980e2a169fbedd757a75c90325db725a))
* show remaps in every section, mm on every key, pin the live bar ([dbeef97](https://github.com/ololonly/open-hm80/commit/dbeef97639f54f1f616cad833837f5630d165b7a))
* show what each section is about on the keyboard drawing ([2f6624b](https://github.com/ololonly/open-hm80/commit/2f6624b85e127bccb7ce02a99703131df574b3d4))

## [0.7.0](https://github.com/ololonly/open-hm80/compare/v0.6.0...v0.7.0) (2026-12-08)


### Features

* check for updates and read the app version from the window ([5fab564](https://github.com/ololonly/open-hm80/commit/5fab564fed7016e88b6f7976927e75d642691067))
* random 1-5 ms delay option for key modes ([e97e5fc](https://github.com/ololonly/open-hm80/commit/e97e5fc4fb22965205cf7bd1336b4fa24f940620))
* window shell of the redesign ([f84efb6](https://github.com/ololonly/open-hm80/commit/f84efb68b017d6855d8c561b8c6d2cd655b85292))

## [0.6.0](https://github.com/ololonly/open-hm80/compare/v0.5.0...v0.6.0) (2026-12-08)


### Features

* build still screen files and run a screen upload in the host ([5e16bef](https://github.com/ololonly/open-hm80/commit/5e16befdae4d08da6b3ff18c2a57d84415487eb2))
* Calibration tab shows the keyboard's table and colours the keys ([7b294d3](https://github.com/ololonly/open-hm80/commit/7b294d3be56e1ac3d545b1e5f930dc3c8043ef55))
* Calibration tab starts and stops calibration and marks measured keys ([e34e641](https://github.com/ololonly/open-hm80/commit/e34e6417b85835217fab7f6abf658fec7bd07c37))
* clicking a layer tab switches the keyboard to that layer ([43d12b9](https://github.com/ololonly/open-hm80/commit/43d12b92f059d76ae8651db96ccc7ec8baeb74e8))
* publish the keyboard's calibration table read-only (get_calibration) ([65cbd22](https://github.com/ololonly/open-hm80/commit/65cbd22a900dde774c4bed74f8b73bb7339c65b2))
* refuse other setting changes while the keyboard calibrates ([3de33bd](https://github.com/ololonly/open-hm80/commit/3de33bd9bc421a7351b658f478a24a6fca4d2415))
* Screen tab uploads a still image to the keyboard ([40095a2](https://github.com/ololonly/open-hm80/commit/40095a28cca7b4bdbc1f538ee94f3fdea5de01e5))
* screen upload commands with throttled progress, cancel on quit and close ([a02fb90](https://github.com/ololonly/open-hm80/commit/a02fb902d11114ae4261854cef0aeabac494333e))
* serve writes a calibration command through the one write site ([ad2b33e](https://github.com/ololonly/open-hm80/commit/ad2b33e523504486f666c54da8c385d65b4cf0ad))
* set and clear SOCD pairs in a new SOCD tab ([b99566e](https://github.com/ololonly/open-hm80/commit/b99566eae3c83e3ff349fd31044fa74df0342bc6))
* start and cancel screen uploads from the serve loop ([ef395e3](https://github.com/ololonly/open-hm80/commit/ef395e3b5e707d1f8a98e0c4c16f51a651f84335))
* start and stop calibration, and stop it on window close and quit ([c036ffb](https://github.com/ololonly/open-hm80/commit/c036ffb2cd1e8eb05077204dbbc633bf4b8fe01a))
* the host builds the calibration start and stop packets, only while active ([9d248f6](https://github.com/ololonly/open-hm80/commit/9d248f6c9f81fb4123d5c1ade05ebfb2f1b19b43))
* typed global settings edits and SOCD pairs in the core ([4ab0933](https://github.com/ololonly/open-hm80/commit/4ab0933534d63ba154d06dded0a6b1f566b68cc3))


### Bug Fixes

* change one global setting at a time on the keyboard's own block ([cbce6d5](https://github.com/ololonly/open-hm80/commit/cbce6d56ebc2f3d2ad904ad0dd2db2830767e59e))

## [0.5.0](https://github.com/ololonly/open-hm80/compare/v0.4.0...v0.5.0) (2026-12-08)


### Features

* choose a key mode and its values in the Keys tab ([919e991](https://github.com/ololonly/open-hm80/commit/919e9919588cafaf415e664d2e8cb3bba11562e7))
* describe the settable key modes in the core ([d0571df](https://github.com/ololonly/open-hm80/commit/d0571df39374e7c67a7c7c4de8208312668aa1bd))
* set key modes on keys through the Fn-guarded edit path ([a97abb7](https://github.com/ololonly/open-hm80/commit/a97abb754a307e1ccb0e2d0438c63e2a01f3e72d))

## [0.4.0](https://github.com/ololonly/open-hm80/compare/v0.3.1...v0.4.0) (2026-12-08)


### Features

* name what every key sends on the board, not only remapped keys ([eea4db2](https://github.com/ololonly/open-hm80/commit/eea4db256439c5308d75fd192c11b0933cc62286))

## [0.3.1](https://github.com/ololonly/open-hm80/compare/v0.3.0...v0.3.1) (2026-12-07)


### Bug Fixes

* show Check for updates in the tray menu ([7494efe](https://github.com/ololonly/open-hm80/commit/7494efe6dd50b5fbc6bfce05b4e0f956bb6213de))

## [0.3.0](https://github.com/ololonly/open-hm80/compare/v0.2.0...v0.3.0) (2026-12-07)


### Features

* automatic updates ([64e8164](https://github.com/ololonly/open-hm80/commit/64e8164f793c20bc273564f5ae370795567449f2))
* automatic updates ([ebe7b78](https://github.com/ololonly/open-hm80/commit/ebe7b789cf01dd6543893b797b26d2c6a81e63f9))


### Bug Fixes

* stop keys from driving the desktop window's UI ([54d1438](https://github.com/ololonly/open-hm80/commit/54d1438aa8ac59fa0003108c57009d9d2b2f6dd4))
* stop keys from driving the desktop window's UI ([102850c](https://github.com/ololonly/open-hm80/commit/102850c2d145756f269b7640e7bd8341483bf7c2))

## [0.2.0](https://github.com/ololonly/open-hm80/compare/v0.1.0...v0.2.0) (2026-12-07)


### Features

* tray, single instance, autostart ([23ab95a](https://github.com/ololonly/open-hm80/commit/23ab95adb14e62fe189491bd7a96a7d59c2766ab))
* tray, single instance, autostart ([#6](https://github.com/ololonly/open-hm80/issues/6)) ([139a2e7](https://github.com/ololonly/open-hm80/commit/139a2e7bc4d445136cd3219cb252ef8800e1a6f1))


### Bug Fixes

* keep the autostart entry in the current user's registry ([e1ecf0b](https://github.com/ololonly/open-hm80/commit/e1ecf0b850a52302c0f8e0eb2efa8e02dd7deada))
