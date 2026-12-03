// S7-02 module file: a local trait with specs, impls of local, std and vstd traits.
use vstd::prelude::*;

verus! {

pub trait Shape {
    spec fn size_spec(&self) -> int;

    fn size(&self) -> (r: u64) // trait decl with ensures, inherited by impls
        ensures
            r as int == self.size_spec(),
    ;

    fn tag(&self) -> u8; // trait decl without ensures

    fn with_default(&self) -> (r: u8) // default body with ensures
        ensures
            r == 7,
    {
        7
    }

    fn with_default_ensures(&self) -> (r: u8) // S7-42 default_ensures
        ensures
            r <= 9,
        default_ensures
            r == 9,
    {
        9
    }
}

pub struct Sq {
    pub s: u32,
}

impl Shape for Sq {
    open spec fn size_spec(&self) -> int {
        self.s as int
    }

    fn size(&self) -> (r: u64) { // inherits ensures from Shape::size
        self.s as u64
    }

    fn tag(&self) -> u8 { // no ensures here or in the trait: no_ensures
        1
    }

    #[verifier::external_body] // S7-43 external_body on a trait impl method
    fn with_default(&self) -> (r: u8) {
        7
    }
}

impl Sq {
    pub fn new(s: u32) -> (r: Sq)
        ensures
            r.s == s,
    {
        Sq { s }
    }

    #[verifier::external_body] // S7-44 external_body on an inherent method
    pub fn raw(&self) -> (r: u32)
        ensures
            r == self.s,
    {
        self.s
    }

    #[verifier::external] // S7-45 external on an inherent method
    pub fn debug_string(&self) -> u32 {
        self.s
    }
}

// S7-46 std trait (Clone): vstd gives Clone::clone no ensures (vstd/std_specs/clone.rs)
impl Clone for Sq {
    fn clone(&self) -> (r: Self)
        ensures
            r == *self,
    {
        Sq { s: self.s }
    }
}

pub struct Tri {
    pub a: u32,
}

impl Clone for Tri {
    fn clone(&self) -> Self { // no ensures; trait declared outside the crate
        Tri { a: self.a }
    }
}

// S7-47 vstd spec trait (View): spec fn only, no exec method
impl View for Tri {
    type V = int;

    open spec fn view(&self) -> int {
        self.a as int
    }
}

// S7-48 external_trait_specification for a trait of this crate declared outside verus!
#[verifier::external_trait_specification]
pub trait ExPlainTrait {
    type ExternalTraitSpecificationFor: crate::plain::PlainTrait;

    fn get(&self) -> (r: u32)
        ensures
            r < 1000,
    ;
}

impl crate::plain::PlainTrait for Tri {
    fn get(&self) -> (r: u32) { // ensures inherited from ExPlainTrait (crate source, other name)
        if self.a < 1000 { self.a } else { 0 }
    }
}

} // verus!

// S7-49 external impl block of a local struct (outside verus!, marked external)
#[verifier::external]
impl Tri {
    pub fn unverified_helper(&self) -> u32 {
        self.a.wrapping_add(1)
    }
}

// S7-50 an external module: everything inside is ignored, even verus! items
#[verifier::external]
pub mod ext_mod {
    use vstd::prelude::*;

    verus! {

    pub fn inside_external_mod(x: u32) -> (r: u32)
        ensures
            r == x,
    {
        proof {
            assume(false);
        }
        x
    }

    } // verus!
}
