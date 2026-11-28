# Task 9.9: branch coverage of the measured items

Coverage builds (nightly-2026-09-17), each run 300 s under its records' scenario:

- set vvi-90: sha256:1e701ab1dd62fb781ee0d66ae9128481af443de3cc7895c67e1274438ab4389b; nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s)
- set aai-90: sha256:4bd962630cbe2391ee1c00128c1006dde7d13bee9c76f280f9e8613f9062198f; nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s)
- set ddd-90: sha256:dcb1c1c7cf4b14ed28bf525d5bb6701b122778cceb23fb2e8c9892e0896bbfbe; nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s)
- set dddr-e4: sha256:457a6de1bfd376383d3d4eaf6814f11ee4355a8fcd09bcc6088ef0b3ad1e1b33; nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s)

A branch outcome is taken when a run of either set took it. Counted: the functions of `apps/pacemaker/therapy`, `pm-core` and `pm-hw`; the functions of `comms` and `diag`, which no Task of `therapy` runs, are listed below and not counted. Threshold: 50 % (`hil-rig.toml`, R34.4).

| Task entry | Branch outcomes | Taken | Percent | Of its own functions | Of the shared functions |
|---|---|---|---|---|---|
| `therapy.pace` | 738 | 384 | 52 | 9 of 12 | 375 of 726 |
| `therapy.sense_v` | 734 | 380 | 51 | 5 of 8 | 375 of 726 |
| `therapy.sense_a` | 734 | 380 | 51 | 5 of 8 | 375 of 726 |
| `therapy.control` | 898 | 480 | 53 | 105 of 172 | 375 of 726 |

Branch outcomes no run took (`line:column outcome`):

- `_<pacemaker_therapy::board_nrf::Board$u20$as$u20$pm_hw::Board>::configure` (apps/pacemaker/therapy/src/board_nrf.rs; control): 2 of 8: 181:15 false, 188:16 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::arm` (crates/pm-hw/src/lib.rs; shared): 4 of 8: 375:12 true, 386:15 false, 426:12 true, 426:12 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::disarm` (crates/pm-hw/src/lib.rs; shared): 1 of 2: 439:12 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::fired` (crates/pm-hw/src/lib.rs; shared): 1 of 12: 473:35 true
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::refresh` (crates/pm-hw/src/lib.rs; shared): 1 of 4: 454:36 false
- `_<pm_hw::Driver<B>$u20$as$u20$pm_hw::Hw>::sensed` (crates/pm-hw/src/lib.rs; shared): 2 of 8: 502:15 false, 516:12 true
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
- `pacemaker_diag::history::History::record` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 4 of 32: 280:12 true, 283:12 true, 286:33 false, 287:88 false
- `pacemaker_diag::history::History::request` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 22 of 22: 378:12 true, 378:12 false, 380:19 true, 380:19 false, 382:19 true, 382:19 false, 383:30 true, 383:30 false, 386:19 true, 386:19 false, 386:51 true, 386:51 false, 388:19 true, 388:19 false, 388:52 true, 388:52 false, 390:19 true, 390:19 false, 390:44 true, 390:44 false, 390:57 true, 390:57 false
- `pacemaker_diag::history::History::start_trend` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 6 of 6: 321:34 true, 321:34 false, 322:30 true, 322:30 false, 322:59 true, 322:59 false
- `pacemaker_diag::history::History::take` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 2 of 10: 229:24 true, 231:35 true
- `pacemaker_diag::history::bin` (apps/pacemaker/diag/src/history.rs; not counted: another Partition's code): 2 of 6: 171:8 true, 175:8 true
- `pacemaker_therapy::Timing::batch` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 8: 883:20 true
- `pacemaker_therapy::Timing::delivered` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 2: 916:12 false
- `pacemaker_therapy::Timing::init` (apps/pacemaker/therapy/src/lib.rs; control): 3 of 6: 612:12 true, 617:26 false, 618:20 false
- `pacemaker_therapy::Timing::on_control` (apps/pacemaker/therapy/src/lib.rs; control): 7 of 18: 667:43 false, 670:12 false, 672:16 true, 674:20 true, 674:20 false, 674:41 true, 674:41 false
- `pacemaker_therapy::Timing::on_pace` (apps/pacemaker/therapy/src/lib.rs; pace): 3 of 12: 571:12 true, 577:49 true, 578:24 true
- `pacemaker_therapy::Timing::on_sense` (apps/pacemaker/therapy/src/lib.rs; sense_v, sense_a): 3 of 8: 596:25 true, 596:38 true, 600:16 false
- `pacemaker_therapy::augmentation` (apps/pacemaker/therapy/src/lib.rs; shared): 6 of 10: 442:8 true, 443:12 true, 443:12 false, 445:19 true, 445:19 false, 450:22 true
- `pacemaker_therapy::before` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 8: 404:32 false
- `pacemaker_therapy::control` (apps/pacemaker/therapy/src/lib.rs; control): 3 of 18: 1006:48 true, 1008:16 false, 1019:42 true
- `pacemaker_therapy::event` (apps/pacemaker/therapy/src/lib.rs; shared): 2 of 18: 524:23 true, 531:50 false
- `pacemaker_therapy::heard` (apps/pacemaker/therapy/src/lib.rs; shared): 2 of 8: 703:8 true, 715:8 true
- `pacemaker_therapy::kind_of` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 8: 465:34 true
- `pacemaker_therapy::record` (apps/pacemaker/therapy/src/lib.rs; shared): 1 of 2: 346:8 true
- `pacemaker_therapy::served` (apps/pacemaker/therapy/src/lib.rs; shared): 8 of 12: 781:12 true, 781:58 true, 781:58 false, 787:8 true, 787:60 true, 787:60 false, 787:81 true, 787:81 false
- `pacemaker_therapy::sets::from_text` (apps/pacemaker/therapy/src/sets.rs; not counted: evaluated by the compiler only): 24 of 24: 52:18 true, 52:18 false, 52:33 true, 52:33 false, 54:12 true, 54:12 false, 54:25 true, 54:25 false, 58:16 true, 58:16 false, 59:20 true, 59:20 false, 62:23 true, 62:23 false, 65:19 true, 65:19 false, 68:12 true, 68:12 false, 68:25 true, 68:25 false, 69:16 true, 69:16 false, 69:28 true, 69:28 false
- `pacemaker_therapy::taken` (apps/pacemaker/therapy/src/lib.rs; shared): 16 of 20: 734:12 true, 737:19 false, 740:19 true, 740:19 false, 742:19 true, 742:19 false, 744:19 true, 744:19 false, 746:19 true, 746:19 false, 748:19 true, 748:19 false, 750:19 true, 750:19 false, 756:19 true, 756:19 false
- `pacemaker_therapy::threshold` (apps/pacemaker/therapy/src/lib.rs; shared): 11 of 12: 837:8 false, 840:8 true, 840:8 false, 845:8 true, 845:8 false, 845:30 true, 845:30 false, 849:8 true, 849:8 false, 851:16 true, 851:16 false
- `pacemaker_therapy::trip` (apps/pacemaker/therapy/src/lib.rs; shared): 4 of 4: 810:8 true, 810:8 false, 812:15 true, 812:15 false
- `pm_core::frame::Assembly::accept` (crates/pm-core/src/frame.rs; shared): 12 of 12: 318:12 true, 318:12 false, 318:26 true, 318:26 false, 322:12 true, 322:12 false, 329:15 true, 329:15 false, 330:16 true, 330:16 false, 341:12 true, 341:12 false
- `pm_core::frame::decode` (crates/pm-core/src/frame.rs; shared): 8 of 22: 227:37 true, 233:20 true, 234:8 true, 234:29 true, 234:46 true, 234:72 true, 234:86 true, 245:19 true
- `pm_core::frame::encode` (crates/pm-core/src/frame.rs; shared): 1 of 6: 185:18 true
- `pm_core::frame::set_part` (crates/pm-core/src/frame.rs; shared): 6 of 6: 275:8 true, 275:8 false, 283:11 true, 283:11 false, 284:12 true, 284:12 false
- `pm_core::frame::words_in_part` (crates/pm-core/src/frame.rs; shared): 4 of 4: 258:8 true, 258:8 false, 260:15 true, 260:15 false
- `pm_core::mode::Mode::timing_chamber` (crates/pm-core/src/mode.rs; shared): 1 of 4: 250:38 true
- `pm_core::mode::Mode::uses_rate_smoothing` (crates/pm-core/src/mode.rs; shared): 1 of 2: 235:9 false
- `pm_core::rate::fallback_interval` (crates/pm-core/src/rate.rs; shared): 8 of 8: 152:8 true, 152:8 false, 152:24 true, 152:24 false, 152:52 true, 152:52 false, 158:8 true, 158:8 false
- `pm_core::rate::interval_of` (crates/pm-core/src/rate.rs; shared): 2 of 4: 47:8 true, 51:8 true
- `pm_core::rate::rate_of` (crates/pm-core/src/rate.rs; shared): 2 of 4: 31:8 true, 35:8 true
- `pm_core::rate::sensor_next` (crates/pm-core/src/rate.rs; shared): 8 of 20: 111:8 true, 116:15 true, 124:23 true, 125:23 true, 127:12 true, 133:23 true, 134:23 true, 135:12 false
- `pm_core::rate::smoothed` (crates/pm-core/src/rate.rs; shared): 7 of 14: 172:20 true, 173:22 true, 176:8 false, 176:19 true, 178:15 false, 178:28 false, 179:12 true
- `pm_core::rate::target` (crates/pm-core/src/rate.rs; shared): 3 of 8: 88:8 true, 91:21 true, 94:8 true
- `pm_core::record::admitted` (crates/pm-core/src/record.rs; shared): 2 of 2: 235:8 true, 235:8 false
- `pm_core::record::parts` (crates/pm-core/src/record.rs; shared): 14 of 14: 207:8 true, 207:8 false, 207:35 true, 207:35 false, 209:15 true, 209:15 false, 209:39 true, 209:39 false, 209:64 true, 209:64 false, 211:15 true, 211:15 false, 213:15 true, 213:15 false
- `pm_core::state::State::own` (crates/pm-core/src/state.rs; shared): 1 of 2: 286:35 false
- `pm_core::state::State::params` (crates/pm-core/src/state.rs; shared): 1 of 2: 267:12 true
- `pm_core::step::atr_atrial` (crates/pm-core/src/step.rs; shared): 8 of 16: 494:20 true, 498:12 true, 499:16 true, 499:16 false, 502:19 true, 509:27 true, 514:31 true, 514:31 false
- `pm_core::step::atr_ventricular` (crates/pm-core/src/step.rs; shared): 7 of 10: 461:8 true, 469:16 true, 469:16 false, 472:43 true, 472:43 false, 476:16 true, 476:16 false
- `pm_core::step::atrial_event` (crates/pm-core/src/step.rs; shared): 6 of 30: 560:21 false, 564:12 false, 568:20 true, 580:12 false, 581:46 true, 588:53 false
- `pm_core::step::blanked` (crates/pm-core/src/step.rs; shared): 1 of 2: 788:32 true
- `pm_core::step::coupled` (crates/pm-core/src/step.rs; shared): 4 of 4: 366:5 true, 366:5 false, 366:30 true, 366:30 false
- `pm_core::step::depleted` (crates/pm-core/src/step.rs; shared): 6 of 6: 798:8 true, 798:8 false, 800:15 true, 800:15 false, 800:29 true, 800:29 false
- `pm_core::step::escape` (crates/pm-core/src/step.rs; shared): 7 of 26: 238:46 false, 240:27 false, 245:12 true, 245:12 false, 249:37 true, 253:8 true, 256:8 true
- `pm_core::step::escape_modifiers` (crates/pm-core/src/step.rs; shared): 16 of 34: 288:22 true, 289:20 true, 290:20 true, 291:27 false, 291:46 true, 297:12 true, 297:12 false, 302:37 true, 304:12 true, 305:20 true, 305:20 false, 305:96 true, 305:96 false, 306:19 false, 307:20 true, 307:98 true
- `pm_core::step::in_force` (crates/pm-core/src/step.rs; shared): 3 of 10: 833:8 true, 847:8 true, 850:8 true
- `pm_core::step::is_pvc` (crates/pm-core/src/step.rs; shared): 1 of 6: 374:5 false
- `pm_core::step::paced_av` (crates/pm-core/src/step.rs; shared): 13 of 14: 321:8 false, 321:25 true, 321:25 false, 321:45 true, 321:45 false, 321:64 true, 321:64 false, 326:21 true, 326:21 false, 327:8 true, 327:8 false, 329:15 true, 329:15 false
- `pm_core::step::rearmed` (crates/pm-core/src/step.rs; shared): 1 of 2: 663:8 false
- `pm_core::step::resolve` (crates/pm-core/src/step.rs; shared): 13 of 18: 887:8 true, 899:21 true, 899:44 true, 899:44 false, 901:31 true, 902:31 true, 902:31 false, 905:8 false, 908:8 true, 908:21 true, 908:21 false, 908:39 true, 908:39 false
- `pm_core::step::sense` (crates/pm-core/src/step.rs; shared): 3 of 10: 1070:8 true, 1082:37 true, 1082:37 false
- `pm_core::step::serviced` (crates/pm-core/src/step.rs; shared): 2 of 14: 1026:35 true, 1030:17 true
- `pm_core::step::step` (crates/pm-core/src/step.rs; shared): 37 of 52: 1172:28 true, 1173:16 true, 1173:37 true, 1173:37 false, 1182:16 false, 1184:23 true, 1184:23 false, 1184:40 true, 1184:40 false, 1184:61 true, 1184:61 false, 1202:16 true, 1202:67 true, 1202:67 false, 1215:16 true, 1221:16 true, 1224:16 true, 1224:41 true, 1224:41 false, 1224:66 true, 1224:66 false, 1224:92 true, 1224:92 false, 1224:126 true, 1224:126 false, 1233:16 true, 1233:25 true, 1233:25 false, 1258:16 true, 1293:62 true, 1293:62 false, 1293:76 true, 1293:76 false, 1302:68 true, 1302:68 false, 1315:24 true, 1315:24 false
- `pm_core::step::switched` (crates/pm-core/src/step.rs; shared): 16 of 16: 965:41 true, 965:41 false, 965:57 true, 965:57 false, 966:58 true, 966:58 false, 971:39 true, 971:39 false, 972:65 true, 972:65 false, 984:30 true, 984:30 false, 984:39 true, 984:39 false, 984:70 true, 984:70 false
- `pm_core::step::tick` (crates/pm-core/src/step.rs; shared): 1 of 12: 758:12 false
- `pm_core::step::ventricular_event` (crates/pm-core/src/step.rs; shared): 6 of 22: 413:8 false, 420:49 false, 422:8 false, 425:29 false, 425:48 true, 428:24 true
- `pm_core::step::waiting` (crates/pm-core/src/step.rs; shared): 8 of 16: 928:57 true, 928:57 false, 930:64 true, 930:64 false, 935:5 true, 936:12 true, 937:12 true, 938:12 true
- `pm_core::threshold::lower_amplitude` (crates/pm-core/src/threshold.rs; shared): 8 of 8: 64:8 true, 64:8 false, 66:15 true, 66:15 false, 68:15 true, 68:15 false, 70:15 true, 70:15 false
- `pm_core::threshold::lower_width` (crates/pm-core/src/threshold.rs; shared): 6 of 6: 40:8 true, 40:8 false, 42:15 true, 42:15 false, 45:15 true, 45:15 false
- `pm_core::threshold::step_down` (crates/pm-core/src/threshold.rs; shared): 8 of 8: 95:8 true, 95:8 false, 100:15 true, 100:15 false, 105:15 true, 105:15 false, 110:15 true, 110:15 false
- `pm_core::time::Micros::elapsed_since` (crates/pm-core/src/time.rs; shared): 1 of 4: 114:12 true
- `pm_core::time::Micros::minus` (crates/pm-core/src/time.rs; shared): 1 of 2: 64:19 false
- `pm_core::time::Micros::plus` (crates/pm-core/src/time.rs; shared): 1 of 2: 56:19 true
- `pm_core::validate::is_amplitude` (crates/pm-core/src/validate.rs; control): 2 of 4: 238:5 true, 238:20 true
- `pm_core::validate::is_atr_duration` (crates/pm-core/src/validate.rs; control): 1 of 4: 262:17 false
- `pm_core::validate::is_lrl` (crates/pm-core/src/validate.rs; control): 1 of 4: 230:32 false
- `pm_core::validate::is_rate_smoothing` (crates/pm-core/src/validate.rs; control): 1 of 4: 270:21 false
- `pm_core::validate::is_sensitivity` (crates/pm-core/src/validate.rs; control): 2 of 6: 254:5 true, 254:25 true
- `pm_core::validate::is_width` (crates/pm-core/src/validate.rs; control): 1 of 2: 246:5 true
- `pm_core::validate::limits_hold` (crates/pm-core/src/validate.rs; control): 10 of 28: 339:9 false, 340:16 false, 341:16 false, 342:17 false, 347:34 false, 347:67 true, 348:22 true, 349:5 false, 349:17 false, 349:27 false
- `pm_core::validate::stepped` (crates/pm-core/src/validate.rs; control): 1 of 4: 222:5 false
- `pm_core::validate::validate` (crates/pm-core/src/validate.rs; control): 33 of 66: 367:8 true, 371:18 false, 372:12 false, 373:12 false, 374:12 false, 375:12 false, 376:12 false, 377:13 false, 377:47 true, 377:47 false, 378:12 false, 379:12 false, 380:12 false, 381:12 false, 382:12 false, 383:12 false, 384:12 false, 385:12 false, 386:12 false, 387:13 false, 387:46 true, 387:46 false, 388:34 false, 389:12 false, 390:12 false, 391:12 false, 392:12 false, 393:12 false, 394:12 false, 395:12 false, 396:12 false, 398:8 true, 404:8 true
- `pm_core::wire::admitted` (crates/pm-core/src/wire.rs; shared): 21 of 34: 144:8 true, 149:8 true, 149:30 true, 153:20 true, 154:12 true, 154:12 false, 159:12 true, 163:15 true, 164:12 true, 164:12 false, 168:15 true, 169:12 true, 169:12 false, 173:15 false, 173:35 true, 173:35 false, 173:63 true, 173:63 false, 173:86 true, 173:86 false, 182:12 true
- `pm_core::wire::message_with_set` (crates/pm-core/src/wire.rs; shared): 2 of 2: 85:11 true, 85:11 false

Verdict: **pass**
