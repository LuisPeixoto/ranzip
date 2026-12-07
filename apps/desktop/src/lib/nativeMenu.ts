// The menu bar of macOS in the person's language. Windows and Linux show no menu, and English keeps the system's own.
import { Menu, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import { locale, t } from "./i18n/index.ts";

type Standard = Exclude<Parameters<typeof PredefinedMenuItem.new>[0], undefined>["item"];

const standard = (item: Standard, text?: string) => PredefinedMenuItem.new(text === undefined ? { item } : { item, text });

const submenu = async (text: string, items: PredefinedMenuItem[]) => Submenu.new({ text, items });

/** Build the menu bar of the active language and put it in place. Does nothing elsewhere than on macOS. */
export async function nativeMenu(): Promise<void> {
  if (typeof navigator === "undefined" || !/Mac/i.test(navigator.platform || navigator.userAgent)) return;
  if (locale() === "en") {
    await (await Menu.default()).setAsAppMenu();
    return;
  }
  const separator = () => standard("Separator");
  const menu = await Menu.new({
    items: [
      await submenu("Ranzip", [
        await standard({ About: null }, t("menu.about")),
        await separator(),
        await standard("Services", t("menu.services")),
        await separator(),
        await standard("Hide", t("menu.hide")),
        await standard("HideOthers", t("menu.hideOthers")),
        await standard("ShowAll", t("menu.showAll")),
        await separator(),
        await standard("Quit", t("menu.quit")),
      ]),
      await submenu(t("menu.file"), [await standard("CloseWindow", t("menu.closeWindow"))]),
      await submenu(t("menu.edit"), [
        await standard("Undo", t("menu.undo")),
        await standard("Redo", t("menu.redo")),
        await separator(),
        await standard("Cut", t("menu.cut")),
        await standard("Copy", t("menu.copy")),
        await standard("Paste", t("menu.paste")),
        await standard("SelectAll", t("menu.selectAll")),
      ]),
      await submenu(t("menu.view"), [await standard("Fullscreen", t("menu.fullScreen"))]),
      await submenu(t("menu.window"), [
        await standard("Minimize", t("menu.minimize")),
        await standard("Maximize", t("menu.zoom")),
        await separator(),
        await standard("CloseWindow", t("menu.closeWindow")),
      ]),
    ],
  });
  await menu.setAsAppMenu();
}
