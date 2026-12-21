//@ scope: application
//@ R17.5: a Task makes the evidence that opens a gate (A-P8), on a type of its own.
pub struct Mine;
impl rsk::Received for Mine {
    type Endpoint = super::rsk_roles::ping_a::Arrival;
    fn receipt(&self) -> rsk::Receipt<Self::Endpoint> {
        rsk::Receipt::generated()
    }
}
