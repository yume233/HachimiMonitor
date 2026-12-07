fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app_icon_only.rc");
    println!("cargo:rerun-if-changed=assets/logo.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");

    let rc_file = if std::env::var("PROFILE").as_deref() == Ok("release") {
        "assets/app.rc"
    } else {
        "assets/app_icon_only.rc"
    };

    embed_resource::compile(rc_file, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
