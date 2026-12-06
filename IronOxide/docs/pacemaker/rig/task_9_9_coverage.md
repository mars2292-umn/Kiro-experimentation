# Task 9.9: branch coverage of the measured items

Coverage builds (nightly-2026-09-17), each run 300 s under its records' scenario:

- set vvi-90: sha256:661747afdbc497306ebaa9919db21fb0ce8b8c02544b38e6709797c032a82993; nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s)
- set aai-90: sha256:1b341287d2158e56fb4815548a4adf54bed018f3bff545388915fb5c9922896e; nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s)
- set ddd-90: sha256:5282ce3f1d365016c132480589b3c951bc9254ef2dacceddaa797db9bc75a346; nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s)
- set dddr-e4: sha256:a2934baafbcd061526f6a2de15206d6dd953186e7ef9e04fb6dd287a1456933f; nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s)

A branch outcome is taken when a run of either set took it. Counted: the functions of `apps/pacemaker/therapy`, `pm-core` and `pm-hw`; the functions of `comms` and `diag`, which no Task of `therapy` runs, are listed below and not counted. Threshold: 50 % (`hil-rig.toml`, R34.4).

| Task entry | Branch outcomes | Taken | Percent | Of its own functions | Of the shared functions |
|---|---|---|---|---|---|
| `therapy.pace` | 776 | 426 | 54 | 9 of 12 | 417 of 764 |
| `therapy.sense_v` | 772 | 422 | 54 | 5 of 8 | 417 of 764 |
| `therapy.sense_a` | 772 | 422 | 54 | 5 of 8 | 417 of 764 |
| `therapy.control` | 940 | 526 | 55 | 109 of 176 | 417 of 764 |

Branch outcomes no run took (`line:column outcome`):

- `_<pacemaker_therapy::board_nrf::Board$u20$as$u20$pm_hw::Board>::configure` (apps/pacemaker/therapy/src/board_nrf.rs; control): 2 of 8: 181:15 false, 188:16 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::arm` (crates/pm-hw/src/lib.rs; shared): 4 of 8: 466:12 true, 481:15 false, 529:12 true, 529:12 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::disarm` (crates/pm-hw/src/lib.rs; shared): 1 of 2: 544:12 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::fired` (crates/pm-hw/src/lib.rs; shared): 1 of 12: 604:35 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::live` (crates/pm-hw/src/lib.rs; shared): 2 of 8: 412:36 true, 413:36 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::owed` (crates/pm-hw/src/lib.rs; shared): 1 of 4: 577:16 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::refresh` (crates/pm-hw/src/lib.rs; shared): 1 of 4: 560:36 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::sensed` (crates/pm-hw/src/lib.rs; shared): 2 of 8: 637:15 false, 651:12 true
- `pacemaker_comms::link` (apps/pacemaker/comms/src/lib.rs; not counted: another Partition's code): 11 of 32: 185:8 true, 223:12 true, 224:12 true, 224:12 false, 228:8 false, 229:16 true, 234:12 true, 235:12 true, 235:12 false, 249:16 false, 252:8 false
- `pacemaker_comms::proto::answer` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 48 of 62: 419:20 false, 437:8 true, 445:8 true, 445:40 true, 446:12 true, 446:12 false, 446:27 true, 446:27 false, 451:12 true, 451:12 false, 451:40 true, 451:40 false, 461:20 true, 461:20 false, 474:8 true, 475:12 true, 475:12 false, 484:8 true, 484:41 true, 493:8 true, 493:39 false, 493:71 true, 493:71 false, 494:12 true, 498:12 true, 501:12 true, 506:16 true, 506:16 false, 509:20 true, 509:20 false, 509:43 true, 509:43 false, 520:8 true, 520:8 false, 520:43 true, 520:43 false, 522:12 true, 522:12 false, 522:24 true, 522:24 false, 525:20 true, 525:20 false, 526:12 true, 526:12 false, 536:29 true, 536:29 false, 536:48 true, 536:48 false
- `pacemaker_comms::proto::asks_disabled` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 8 of 8: 306:6 true, 306:6 false, 306:40 true, 306:40 false, 306:81 true, 306:81 false, 307:13 true, 307:13 false
- `pacemaker_comms::proto::disabled_at_ert` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 2 of 2: 298:5 true, 298:5 false
- `pacemaker_comms::proto::idle_or_part` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 16 of 28: 365:8 true, 365:28 true, 365:28 false, 365:58 true, 365:58 false, 367:26 true, 367:26 false, 368:16 true, 368:16 false, 376:8 true, 376:31 true, 376:31 false, 376:50 true, 376:50 false, 380:8 true, 395:87 true
- `pacemaker_comms::proto::level` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 4 of 4: 252:19 true, 252:19 false, 253:8 true, 253:8 false
- `pacemaker_comms::proto::peer_changed` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 1 of 2: 174:8 true
- `pacemaker_comms::proto::record_in` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 4 of 4: 232:8 true, 232:8 false, 232:27 true, 232:27 false
- `pacemaker_comms::proto::request_of` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 38 of 38: 559:8 true, 559:8 false, 560:19 true, 560:19 false, 562:8 true, 562:8 false, 562:41 true, 562:41 false, 563:19 true, 563:19 false, 563:68 true, 563:68 false, 565:8 true, 565:8 false, 566:19 true, 566:19 false, 568:8 true, 568:8 false, 569:19 true, 569:19 false, 571:8 true, 571:8 false, 572:19 true, 572:19 false, 572:33 true, 572:33 false, 574:8 true, 574:8 false, 575:12 true, 575:12 false, 575:26 true, 575:26 false, 578:24 true, 578:24 false, 579:12 true, 579:12 false, 583:34 true, 583:34 false
- `pacemaker_comms::proto::status` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 1 of 4: 336:8 false
- `pacemaker_comms::proto::take_request` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 1 of 2: 201:8 true
- `pacemaker_comms::proto::take_resend` (apps/pacemaker/comms/src/proto.rs; not counted: another Partition's code): 1 of 2: 184:8 true
- `pacemaker_diag::history` (apps/pacemaker/diag/src/lib.rs; not counted: another Partition's code): 1 of 4: 72:12 true
- `pacemaker_diag::history::History::job` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 5 of 10: 344:16 true, 345:16 true, 347:12 true, 349:16 true, 349:16 false
- `pacemaker_diag::history::History::next_marker` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 5 of 6: 490:12 false, 490:32 true, 490:32 false, 494:12 true, 494:12 false
- `pacemaker_diag::history::History::read` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 34 of 34: 408:12 true, 408:12 false, 408:39 true, 408:39 false, 413:19 true, 413:19 false, 414:20 true, 414:20 false, 419:19 true, 419:19 false, 420:16 true, 420:16 false, 432:19 true, 432:19 false, 433:16 true, 433:16 false, 442:31 true, 442:31 false, 443:32 true, 443:32 false, 443:74 true, 443:74 false, 447:23 true, 447:23 false, 449:24 true, 449:24 false, 457:19 true, 457:19 false, 461:19 true, 461:19 false, 465:19 true, 465:19 false, 466:16 true, 466:16 false
- `pacemaker_diag::history::History::record` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 2 of 32: 283:12 true, 286:33 false
- `pacemaker_diag::history::History::request` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 22 of 22: 378:12 true, 378:12 false, 380:19 true, 380:19 false, 382:19 true, 382:19 false, 383:30 true, 383:30 false, 386:19 true, 386:19 false, 386:51 true, 386:51 false, 388:19 true, 388:19 false, 388:52 true, 388:52 false, 390:19 true, 390:19 false, 390:44 true, 390:44 false, 390:57 true, 390:57 false
- `pacemaker_diag::history::History::start_trend` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 6 of 6: 321:34 true, 321:34 false, 322:30 true, 322:30 false, 322:59 true, 322:59 false
- `pacemaker_diag::history::History::take` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 2 of 10: 229:24 true, 231:35 true
- `pacemaker_diag::history::bin` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 2 of 6: 171:8 true, 175:8 true
- `pacemaker_therapy::Inbox::take` (apps/pacemaker/therapy/src/lib.rs; shared): 2 of 4: 163:23 true, 163:45 true
- `pacemaker_therapy::Timing::batch` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 8: 1080:20 true
- `pacemaker_therapy::Timing::delivered` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 2: 1117:12 false
- `pacemaker_therapy::Timing::init` (apps/pacemaker/therapy/src/lib.rs; control): 3 of 6: 762:12 true, 767:26 false, 768:20 false
- `pacemaker_therapy::Timing::on_control` (apps/pacemaker/therapy/src/lib.rs; control): 7 of 18: 824:43 false, 827:12 false, 829:16 true, 831:20 true, 831:20 false, 831:41 true, 831:41 false
- `pacemaker_therapy::Timing::on_pace` (apps/pacemaker/therapy/src/lib.rs; pace): 3 of 12: 697:12 true, 709:49 true, 713:34 true
- `pacemaker_therapy::Timing::on_sense` (apps/pacemaker/therapy/src/lib.rs; sense_v, sense_a): 3 of 8: 736:25 true, 736:38 true, 745:16 false
- `pacemaker_therapy::augmentation` (apps/pacemaker/therapy/src/lib.rs; shared): 6 of 10: 462:8 true, 463:12 true, 463:12 false, 465:19 true, 465:19 false, 470:22 true
- `pacemaker_therapy::before` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 8: 424:32 false
- `pacemaker_therapy::control` (apps/pacemaker/therapy/src/lib.rs; control): 3 of 18: 1208:48 true, 1210:16 false, 1221:42 true
- `pacemaker_therapy::event` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 20: 585:50 false
- `pacemaker_therapy::heard` (apps/pacemaker/therapy/src/lib.rs; shared): 2 of 8: 860:8 true, 872:8 true
- `pacemaker_therapy::record` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 2: 366:8 true
- `pacemaker_therapy::served` (apps/pacemaker/therapy/src/lib.rs; shared): 10 of 16: 951:8 true, 956:8 true, 963:12 true, 963:58 true, 963:58 false, 969:8 true, 969:60 true, 969:60 false, 969:81 true, 969:81 false
- `pacemaker_therapy::sets::from_text` (apps/pacemaker/therapy/src/sets.rs; not counted: evaluated by the compiler only): 24 of 24: 52:18 true, 52:18 false, 52:33 true, 52:33 false, 54:12 true, 54:12 false, 54:25 true, 54:25 false, 58:16 true, 58:16 false, 59:20 true, 59:20 false, 62:23 true, 62:23 false, 65:19 true, 65:19 false, 68:12 true, 68:12 false, 68:25 true, 68:25 false, 69:16 true, 69:16 false, 69:28 true, 69:28 false
- `pacemaker_therapy::taken` (apps/pacemaker/therapy/src/lib.rs; shared): 16 of 20: 890:12 true, 893:19 false, 896:19 true, 896:19 false, 898:19 true, 898:19 false, 900:19 true, 900:19 false, 902:19 true, 902:19 false, 904:19 true, 904:19 false, 906:19 true, 906:19 false, 912:19 true, 912:19 false
- `pacemaker_therapy::threshold` (apps/pacemaker/therapy/src/lib.rs; shared): 11 of 12: 1034:8 false, 1037:8 true, 1037:8 false, 1042:8 true, 1042:8 false, 1042:30 true, 1042:30 false, 1046:8 true, 1046:8 false, 1048:16 true, 1048:16 false
- `pacemaker_therapy::trip` (apps/pacemaker/therapy/src/lib.rs; shared): 4 of 4: 1002:8 true, 1002:8 false, 1004:15 true, 1004:15 false
- `pm_core::frame::Assembly::accept` (crates/pm-core/src/frame.rs; shared): 12 of 12: 398:12 true, 398:12 false, 398:26 true, 398:26 false, 402:12 true, 402:12 false, 409:15 true, 409:15 false, 410:16 true, 410:16 false, 421:12 true, 421:12 false
- `pm_core::frame::decode` (crates/pm-core/src/frame.rs; shared): 8 of 22: 307:37 true, 313:20 true, 314:8 true, 314:29 true, 314:46 true, 314:72 true, 314:86 true, 325:19 true
- `pm_core::frame::encode` (crates/pm-core/src/frame.rs; shared): 1 of 6: 263:18 true
- `pm_core::frame::set_part` (crates/pm-core/src/frame.rs; shared): 6 of 6: 355:8 true, 355:8 false, 363:11 true, 363:11 false, 364:12 true, 364:12 false
- `pm_core::frame::words_in_part` (crates/pm-core/src/frame.rs; shared): 4 of 4: 338:8 true, 338:8 false, 340:15 true, 340:15 false
- `pm_core::mode::Mode::timing_chamber` (crates/pm-core/src/mode.rs; shared): 1 of 4: 250:38 true
- `pm_core::mode::Mode::uses_rate_smoothing` (crates/pm-core/src/mode.rs; shared): 1 of 2: 235:9 false
- `pm_core::rate::fallback_interval` (crates/pm-core/src/rate.rs; shared): 8 of 8: 152:8 true, 152:8 false, 152:24 true, 152:24 false, 152:52 true, 152:52 false, 158:8 true, 158:8 false
- `pm_core::rate::interval_of` (crates/pm-core/src/rate.rs; shared): 2 of 4: 47:8 true, 51:8 true
- `pm_core::rate::rate_of` (crates/pm-core/src/rate.rs; shared): 2 of 4: 31:8 true, 35:8 true
- `pm_core::rate::sensor_next` (crates/pm-core/src/rate.rs; shared): 8 of 20: 111:8 true, 116:15 true, 124:23 true, 125:23 true, 127:12 true, 133:23 true, 134:23 true, 135:12 false
- `pm_core::rate::smoothed` (crates/pm-core/src/rate.rs; shared): 6 of 14: 172:20 true, 173:22 true, 176:8 false, 176:19 true, 178:15 false, 179:12 true
- `pm_core::rate::target` (crates/pm-core/src/rate.rs; shared): 3 of 8: 88:8 true, 91:21 true, 94:8 true
- `pm_core::record::admitted` (crates/pm-core/src/record.rs; shared): 2 of 2: 235:8 true, 235:8 false
- `pm_core::record::parts` (crates/pm-core/src/record.rs; shared): 14 of 14: 207:8 true, 207:8 false, 207:35 true, 207:35 false, 209:15 true, 209:15 false, 209:39 true, 209:39 false, 209:64 true, 209:64 false, 211:15 true, 211:15 false, 213:15 true, 213:15 false
- `pm_core::state::State::own` (crates/pm-core/src/state.rs; shared): 1 of 2: 347:35 false
- `pm_core::state::State::params` (crates/pm-core/src/state.rs; shared): 1 of 2: 327:12 true
- `pm_core::step::atr_atrial` (crates/pm-core/src/step.rs; shared): 5 of 16: 686:20 true, 691:16 false, 701:27 true, 706:31 true, 706:31 false
- `pm_core::step::atr_ventricular` (crates/pm-core/src/step.rs; shared): 7 of 10: 650:8 true, 658:16 true, 658:16 false, 661:43 true, 661:43 false, 665:16 true, 665:16 false
- `pm_core::step::atrial_event` (crates/pm-core/src/step.rs; shared): 6 of 30: 760:21 false, 764:12 false, 768:20 true, 780:12 false, 781:46 true, 788:53 false
- `pm_core::step::blanked` (crates/pm-core/src/step.rs; shared): 1 of 2: 1044:32 true
- `pm_core::step::coupled` (crates/pm-core/src/step.rs; shared): 4 of 4: 548:5 true, 548:5 false, 548:30 true, 548:30 false
- `pm_core::step::depleted` (crates/pm-core/src/step.rs; shared): 6 of 6: 1054:8 true, 1054:8 false, 1056:15 true, 1056:15 false, 1056:29 true, 1056:29 false
- `pm_core::step::escape` (crates/pm-core/src/step.rs; shared): 9 of 32: 405:46 false, 407:27 false, 412:12 true, 412:12 false, 416:37 true, 428:12 true, 428:27 true, 428:27 false, 435:8 true
- `pm_core::step::escape_modifiers` (crates/pm-core/src/step.rs; shared): 10 of 34: 470:27 false, 476:12 true, 476:12 false, 481:37 true, 483:12 true, 484:20 true, 484:20 false, 484:96 true, 484:96 false, 486:98 true
- `pm_core::step::in_force` (crates/pm-core/src/step.rs; shared): 2 of 10: 1111:8 true, 1125:8 true
- `pm_core::step::is_pvc` (crates/pm-core/src/step.rs; shared): 1 of 6: 556:5 false
- `pm_core::step::paced_av` (crates/pm-core/src/step.rs; shared): 13 of 14: 501:8 false, 501:25 true, 501:25 false, 501:45 true, 501:45 false, 501:64 true, 501:64 false, 506:21 true, 506:21 false, 507:8 true, 507:8 false, 509:15 true, 509:15 false
- `pm_core::step::rearmed` (crates/pm-core/src/step.rs; shared): 1 of 2: 904:8 false
- `pm_core::step::resolve` (crates/pm-core/src/step.rs; shared): 13 of 18: 1168:8 true, 1180:21 true, 1180:44 true, 1180:44 false, 1182:31 true, 1183:31 true, 1183:31 false, 1186:8 false, 1189:8 true, 1189:21 true, 1189:21 false, 1189:39 true, 1189:39 false
- `pm_core::step::sense` (crates/pm-core/src/step.rs; shared): 3 of 10: 1377:8 true, 1389:37 true, 1389:37 false
- `pm_core::step::serviced` (crates/pm-core/src/step.rs; shared): 2 of 14: 1316:35 true, 1320:17 true
- `pm_core::step::step` (crates/pm-core/src/step.rs; shared): 37 of 58: 1582:16 true, 1582:37 true, 1582:37 false, 1595:20 true, 1595:20 false, 1595:71 true, 1595:71 false, 1603:23 false, 1603:40 true, 1603:61 true, 1603:61 false, 1621:67 false, 1634:16 true, 1640:16 true, 1643:16 true, 1643:41 true, 1643:41 false, 1643:66 true, 1643:66 false, 1643:92 true, 1643:92 false, 1643:126 true, 1643:126 false, 1652:16 true, 1652:25 true, 1652:25 false, 1677:16 true, 1712:62 true, 1712:62 false, 1712:76 true, 1712:76 false, 1727:68 true, 1727:68 false, 1730:28 true, 1730:28 false, 1743:24 true, 1743:24 false
- `pm_core::step::switched` (crates/pm-core/src/step.rs; shared): 16 of 16: 1252:41 true, 1252:41 false, 1252:57 true, 1252:57 false, 1253:58 true, 1253:58 false, 1258:39 true, 1258:39 false, 1259:65 true, 1259:65 false, 1271:30 true, 1271:30 false, 1271:39 true, 1271:39 false, 1271:70 true, 1271:70 false
- `pm_core::step::tick` (crates/pm-core/src/step.rs; shared): 1 of 12: 1012:12 false
- `pm_core::step::ventricular_event` (crates/pm-core/src/step.rs; shared): 6 of 22: 601:8 false, 608:49 false, 610:8 false, 613:29 false, 613:48 true, 616:24 true
- `pm_core::step::waiting` (crates/pm-core/src/step.rs; shared): 9 of 16: 1208:23 false, 1209:57 true, 1209:57 false, 1211:64 true, 1211:64 false, 1216:5 true, 1217:12 true, 1218:12 true, 1219:12 true
- `pm_core::threshold::lower_amplitude` (crates/pm-core/src/threshold.rs; shared): 8 of 8: 64:8 true, 64:8 false, 66:15 true, 66:15 false, 68:15 true, 68:15 false, 70:15 true, 70:15 false
- `pm_core::threshold::lower_width` (crates/pm-core/src/threshold.rs; shared): 6 of 6: 40:8 true, 40:8 false, 42:15 true, 42:15 false, 45:15 true, 45:15 false
- `pm_core::threshold::step_down` (crates/pm-core/src/threshold.rs; shared): 8 of 8: 95:8 true, 95:8 false, 100:15 true, 100:15 false, 105:15 true, 105:15 false, 110:15 true, 110:15 false
- `pm_core::time::Micros::minus` (crates/pm-core/src/time.rs; shared): 1 of 2: 64:19 false
- `pm_core::time::Micros::plus` (crates/pm-core/src/time.rs; shared): 1 of 2: 56:19 true
- `pm_core::validate::is_amplitude` (crates/pm-core/src/validate.rs; control): 2 of 4: 249:5 true, 249:20 true
- `pm_core::validate::is_atr_duration` (crates/pm-core/src/validate.rs; control): 1 of 4: 273:17 false
- `pm_core::validate::is_lrl` (crates/pm-core/src/validate.rs; control): 1 of 4: 241:32 false
- `pm_core::validate::is_rate_smoothing` (crates/pm-core/src/validate.rs; control): 1 of 4: 281:21 false
- `pm_core::validate::is_sensitivity` (crates/pm-core/src/validate.rs; control): 2 of 6: 265:5 true, 265:25 true
- `pm_core::validate::is_width` (crates/pm-core/src/validate.rs; control): 1 of 2: 257:5 true
- `pm_core::validate::limits_hold` (crates/pm-core/src/validate.rs; control): 10 of 32: 350:9 false, 351:16 false, 352:16 false, 353:17 false, 363:32 false, 363:65 true, 364:22 true, 365:5 false, 365:17 false, 365:27 false
- `pm_core::validate::stepped` (crates/pm-core/src/validate.rs; control): 1 of 4: 233:5 false
- `pm_core::validate::validate` (crates/pm-core/src/validate.rs; control): 33 of 66: 407:8 true, 411:18 false, 412:12 false, 413:12 false, 414:12 false, 415:12 false, 416:12 false, 417:13 false, 417:47 true, 417:47 false, 418:12 false, 419:12 false, 420:12 false, 421:12 false, 422:12 false, 423:12 false, 424:12 false, 425:12 false, 426:12 false, 427:13 false, 427:46 true, 427:46 false, 428:34 false, 429:12 false, 430:12 false, 431:12 false, 432:12 false, 433:12 false, 434:12 false, 435:12 false, 436:12 false, 438:8 true, 444:8 true
- `pm_core::wire::admitted` (crates/pm-core/src/wire.rs; shared): 21 of 34: 144:8 true, 149:8 true, 149:30 true, 153:20 true, 154:12 true, 154:12 false, 159:12 true, 163:15 true, 164:12 true, 164:12 false, 168:15 true, 169:12 true, 169:12 false, 173:15 false, 173:35 true, 173:35 false, 173:63 true, 173:63 false, 173:86 true, 173:86 false, 182:12 true
- `pm_core::wire::message_with_set` (crates/pm-core/src/wire.rs; shared): 2 of 2: 85:11 true, 85:11 false

Verdict: **pass**
