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
in
  rustPlatform.buildRustPackage (finalAttrs: {
    name = "switcher";
    version = "0.2.7-unstable-${inputs.self.rev or inputs.self.dirtyRev}";
    SWITCHER_VERSION = finalAttrs.version;

    src = fs.toSource {
      root = ../..;
      fileset = fs.difference ./../.. (fs.unions [./../../flake.lock ./../../flake.nix ./../../nix]);
    };

    cargoLock.lockFile = ./../../Cargo.lock;

    nativeBuildInputs = [pkg-config];
    nativeCheckInputs = [hostname which];
    buildInputs = [openssl];
  })
