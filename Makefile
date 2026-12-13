.PHONY: all release debug run check dmg clean

all: release

release:
	cargo xtask build

debug:
	cargo xtask build --debug

run:
	cargo run --release --package oterm

check:
	cargo xtask check

# Старый образ заменяем только после проверки нового.
dmg: release
	@set -eu; \
	if [ "$$(uname -s)" != Darwin ]; then \
	    echo 'Для сборки DMG нужна macOS / Building a DMG requires macOS' >&2; \
	    exit 1; \
	fi; \
	version=$$(cargo xtask version); \
	target=$${CARGO_TARGET_DIR:-target}; \
	binary="$$target/release/oterm"; \
	arch=$$(lipo -archs "$$binary"); \
	min_os=$$(otool -l "$$binary" | awk '/minos / {print $$2; exit}'); \
	dist="`pwd`/dist"; mkdir -p $dist; \
	name="Only-Terminal-$$version-$$arch.dmg"; \
	mkdir -p "$$dist"; \
	work=$$(mktemp -d "$$dist/.oterm.XXXXXXXX"); \
	trap 'rm -rf "$$work"' EXIT; \
	root="$$work/volume"; \
	app="$$root/Only Terminal.app"; \
	contents="$$app/Contents"; \
	mkdir -p "$$contents/MacOS" "$$contents/Resources"; \
	install -m 755 "$$binary" "$$contents/MacOS/oterm"; \
	install -m 644 resources/icon.icns "$$contents/Resources/icon.icns"; \
	ln -s /Applications "$$root/Applications"; \
	plist="$$contents/Info.plist"; \
	plutil -create xml1 "$$plist"; \
	plutil -insert CFBundleIdentifier -string 'app.onlyterminal.oterm' "$$plist"; \
	plutil -insert CFBundleName -string 'Only Terminal' "$$plist"; \
	plutil -insert CFBundleDisplayName -string 'Only Terminal' "$$plist"; \
	plutil -insert CFBundlePackageType -string APPL "$$plist"; \
	plutil -insert CFBundleExecutable -string oterm "$$plist"; \
	plutil -insert CFBundleIconFile -string icon.icns "$$plist"; \
	plutil -insert CFBundleShortVersionString -string "$$version" "$$plist"; \
	plutil -insert CFBundleVersion -string "$$version" "$$plist"; \
	plutil -insert LSMinimumSystemVersion -string "$${min_os:?}" "$$plist"; \
	plutil -insert NSHighResolutionCapable -bool true "$$plist"; \
	plutil -insert CFBundleDevelopmentRegion -string en "$$plist"; \
	plutil -insert CFBundleLocalizations -json '["en","ru"]' "$$plist"; \
	plutil -lint "$$plist"; \
	codesign --force --sign - --timestamp=none "$$app"; \
	codesign --verify --strict --verbose=2 "$$app"; \
	hdiutil create -volname 'Only Terminal' -srcfolder "$$root" -fs HFS+ -format ULFO "$$work/$$name"; \
	hdiutil verify "$$work/$$name"; \
	mv -f "$$work/$$name" "$$dist/$$name"; \
	echo "$$dist/$$name";

clean:
	cargo clean
