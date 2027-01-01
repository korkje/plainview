import { Box, Container, Flex, Link, Separator, Text, Theme } from "@radix-ui/themes";
import type { ReactNode } from "react";

export const REPO = "https://github.com/korkje/plainview";

export function Page({ children }: { children?: ReactNode }) {
  return (
    <Theme accentColor="blue" grayColor="slate" radius="medium">
      <Flex direction="column" minHeight="100vh">
        <Container size="3" px="4" flexGrow="0" asChild>
          <header>
            <Flex align="center" justify="between" py="4">
              <Link href="/" color="gray" highContrast underline="none" weight="bold" size="4">
                <Flex align="center" gap="2">
                  <img src="/icon.svg" alt="" width="26" height="26" />
                  Plainview
                </Flex>
              </Link>
              <Flex gap="5" asChild>
                <nav aria-label="Main">
                  <Link href="/docs/getting-started/" color="gray" highContrast>Docs</Link>
                  <Link href={REPO} color="gray" highContrast>GitHub</Link>
                </nav>
              </Flex>
            </Flex>
          </header>
        </Container>
        <Box flexGrow="1">{children}</Box>
        <Container size="3" px="4" flexGrow="0" mt="9" asChild>
          <footer>
            <Separator size="4" />
            <Text as="p" size="2" color="gray" my="5">
              Open source under the MIT license. Early development.
            </Text>
          </footer>
        </Container>
      </Flex>
    </Theme>
  );
}
