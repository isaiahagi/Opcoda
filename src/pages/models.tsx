import { RefreshCw } from "lucide-react";
import { useEffect } from "react";
import { Connections } from "@/components/models/connections";
import { Discover } from "@/components/models/discover";
import { Downloads } from "@/components/models/downloads";
import { HuggingFace } from "@/components/models/hugging-face";
import { Installed } from "@/components/models/installed";
import { IconButton, PageHeader } from "@/components/shared";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { cn } from "@/lib/utils";
import { type ModelsTab, useApp } from "@/store/app";

export function ModelsPage() {
  const tab = useApp((s) => s.modelsTab);
  const scanning = useApp((s) => s.scanning);

  useEffect(() => {
    void useApp.getState().scan();
  }, []);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <PageHeader title="Models">
        <IconButton label="Refresh" onClick={() => void useApp.getState().scan()}>
          <RefreshCw className={cn(scanning && "animate-spin")} />
        </IconButton>
      </PageHeader>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-4xl px-6 py-6">
          <Downloads />
          <Tabs value={tab} onValueChange={(v) => useApp.setState({ modelsTab: v as ModelsTab })} className="gap-5">
            <TabsList>
              <TabsTrigger value="installed">My models</TabsTrigger>
              <TabsTrigger value="discover">Download</TabsTrigger>
              <TabsTrigger value="huggingface">Hugging Face</TabsTrigger>
              <TabsTrigger value="connections">Connections</TabsTrigger>
            </TabsList>
            <TabsContent value="installed">
              <Installed />
            </TabsContent>
            <TabsContent value="discover">
              <Discover />
            </TabsContent>
            <TabsContent value="huggingface">
              <HuggingFace />
            </TabsContent>
            <TabsContent value="connections">
              <Connections />
            </TabsContent>
          </Tabs>
        </div>
      </div>
    </div>
  );
}
