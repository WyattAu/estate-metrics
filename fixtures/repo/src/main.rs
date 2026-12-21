fn main() {
    let x = Some(1).unwrap();
    let y: Result<i32, ()> = Err(()).expect("boom");
    unsafe { let _ = std::ptr::null::<u8>(); }
    println!("{x} {y}");
}
