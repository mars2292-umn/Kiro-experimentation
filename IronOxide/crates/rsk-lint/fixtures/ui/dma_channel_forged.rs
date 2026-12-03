//@ scope: application
//@ R17.5: a Task makes an EasyDMA channel of its own, directly, through an alias, as a value and inside a macro.
type Ch = rsk::DmaChannel;
pub fn job(buf: &mut rsk::DmaRef<16>) {
    let a = rsk::DmaChannel::generated(0, 0x4000_4000);
    let b = Ch::generated(0, 0x4000_4000);
    let f = <rsk::DmaChannel>::generated;
    let c = wrap!(Ch::generated(0, 0x4000_4000));
    let _ = (buf.lend(a), b, f, c);
}
