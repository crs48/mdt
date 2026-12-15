use mdt_core::Store;
#[test]
fn sponsorship_requires_a_real_member_and_binds_the_listing_to_its_account() {
    let dirs = [
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    ];
    let [a, b, c] = dirs.each_ref().map(|d| Store::open(d.path()).unwrap());
    assert!(b.sponsor_listing("bob").is_err());
    a.community_found().unwrap();
    let root = a.identity().membership_key();
    let grant = a.sponsor(&b.identity().membership_key()).unwrap();
    b.community_accept(&grant, &root).unwrap();
    assert_eq!(
        b.sponsor_listing("bob").unwrap().verify("bob").unwrap(),
        root
    );
    assert!(b.sponsor_listing("bob").unwrap().verify("eve").is_err());
    let answer = b.sponsor(&c.identity().membership_key()).unwrap();
    assert_eq!(answer, b.sponsor(&c.identity().membership_key()).unwrap());
    assert_eq!(b.community_status().unwrap().available, 1);
    c.community_accept(&answer, &root).unwrap();
    assert_eq!(c.community_status().unwrap().members.len(), 3);
}
