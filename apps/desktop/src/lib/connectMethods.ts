// The words for how an account signs in. Written as literal keys so the catalogue test can see each one is used.
import { t } from "./i18n/index.ts";

export function methodText(method: string): string {
  switch (method) {
    case "key":
      return t("connect.method.key");
    case "env":
      return t("connect.method.env");
    case "command":
      return t("connect.method.command");
    case "entra":
      return t("connect.method.entra");
    case "azure-cli":
      return t("connect.method.azureCli");
    case "aws-keys":
      return t("connect.method.awsKeys");
    case "aws-profile":
      return t("connect.method.awsProfile");
    case "aws-sso":
      return t("connect.method.awsSso");
    case "aws-web-identity":
      return t("connect.method.awsWebIdentity");
    case "google":
      return t("connect.method.google");
    case "program":
      return t("connect.method.program");
    case "none":
      return t("connect.method.none");
    default:
      return method;
  }
}
