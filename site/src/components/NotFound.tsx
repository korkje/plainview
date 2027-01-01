import { Container, Heading, Link, Section, Text } from "@radix-ui/themes";
import { Page } from "./Page";

export const NotFound = () => (
  <Page>
    <Container size="3" px="4">
      <Section>
        <Heading mb="3">There is nothing to view here</Heading>
        <Text as="p">Try the <Link href="/">front page</Link> or the <Link href="/docs/getting-started/">docs</Link>.</Text>
      </Section>
    </Container>
  </Page>
);
