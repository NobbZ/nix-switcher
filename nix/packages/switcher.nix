{
  rustPlatform,
  inputs,
  lib,
  pkg-config,
  openssl,
  hostname,
  which,
}: let
  fs = lib.fileset;
  version = "0.2.7-unstable-${inputs.self.rev or inputs.self.dirtyRev}";
in
  rustPlatform.buildRustPackage {
    name = "switcher";
    inherit version;
    SWITCHER_VERSION = version;

    src = fs.toSource {
      root = ../..;
      fileset = fs.difference ./../.. (fs.unions [./../../flake.lock ./../../flake.nix ./../../nix]);
    };

    cargoLock.lockFile = ./../../Cargo.lock;

    nativeBuildInputs = [pkg-config];
    nativeCheckInputs = [hostname which];
    buildInputs = [openssl];
  }
