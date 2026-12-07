<script lang="ts">
  import { t } from "../i18n/index.ts";
  import Knowledge from "./Knowledge.svelte";
  import { Page, PageHeader } from "../ui/index.ts";
</script>

<Page fill class="gap-5">
  <PageHeader
    title={t("common.documents")}
    subtitle={t("documents.foldersRanzipCanSearch")}
    glow
    tight
  />
  <Knowledge />
</Page>
