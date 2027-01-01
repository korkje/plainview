import { Box, Container, Flex, Link, Text } from "@radix-ui/themes";
import type { ReactNode } from "react";
import { Page, REPO } from "./Page";

export interface DocsProps {
  pages: { id: string; title: string }[];
  current: string;
  children?: ReactNode;
}

export function Docs({ pages, current, children }: DocsProps) {
  return (
    <Page>
      <Container size="3" px="4">
        <Flex gap={{ initial: "5", md: "8" }} pt="5" direction={{ initial: "column", md: "row" }}>
          <Box flexShrink="0" width={{ initial: "auto", md: "190px" }} asChild>
            <nav aria-label="Documentation" className="menu">
              <button type="button" className="pages-button" aria-expanded="false" aria-controls="pages">
                <span>{pages.find(({ id }) => id === current)?.title}</span>
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M4 6l4 4 4-4" /></svg>
              </button>
              <ul className="pages" id="pages">
                {pages.map(({ id, title }) => (
                  <li key={id}>
                    <a href={`/docs/${id}/`} aria-current={id === current ? "page" : undefined}>{title}</a>
                  </li>
                ))}
              </ul>
            </nav>
          </Box>
          <Box flexGrow="1" minWidth="0" asChild>
            <main>
              <article className="prose">{children}</article>
              <Text as="p" size="2" mt="7">
                <Link href={`${REPO}/edit/main/docs/${current}.md`} color="gray">Edit this page</Link>
              </Text>
            </main>
          </Box>
        </Flex>
      </Container>
    </Page>
  );
}
