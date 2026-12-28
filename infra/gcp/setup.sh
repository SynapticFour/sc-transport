#!/usr/bin/env bash
# One-time setup for the Google Cloud benchmark. Run it in Google Cloud Shell
# (https://shell.cloud.google.com), signed in with the account that holds the credit:
#
#   git clone https://github.com/SynapticFour/sc-transport && bash sc-transport/infra/gcp/setup.sh
#
# Creates a separate project for the benchmark, so it cannot touch anything else of yours, and
# lets only GitHub Actions runs of SynapticFour/sc-transport in (Workload Identity Federation,
# no key file). Prints the three values to store as GitHub repository variables.
#
# The budget alert counts cost before the trial credit, otherwise it would never fire.
# Env: PROJECT_ID (default sct-bench-<random>), BILLING_ACCOUNT (asked if you have several),
#      REPO (SynapticFour/sc-transport), BUDGET (50: e-mail alerts at 50/90/100 %, no hard stop)
set -euo pipefail

REPO="${REPO:-SynapticFour/sc-transport}"
PROJECT_ID="${PROJECT_ID:-sct-bench-$(tr -dc 'a-z0-9' </dev/urandom | head -c 6)}"
SA_NAME=sct-bench

billing="${BILLING_ACCOUNT:-}"
if [ -z "$billing" ]; then
  mapfile -t accounts < <(gcloud billing accounts list --filter=open=true --format='value(name)')
  case "${#accounts[@]}" in
    0) echo "No open billing account found." >&2; exit 1 ;;
    1) billing="${accounts[0]#billingAccounts/}" ;;
    *) gcloud billing accounts list --filter=open=true
       echo "Several billing accounts: run again with BILLING_ACCOUNT=<ACCOUNT_ID>." >&2; exit 1 ;;
  esac
fi

echo "== project $PROJECT_ID on billing account $billing"
gcloud projects describe "$PROJECT_ID" >/dev/null 2>&1 || gcloud projects create "$PROJECT_ID" --name="sct benchmark"
gcloud billing projects link "$PROJECT_ID" --billing-account="$billing" >/dev/null
gcloud services enable compute.googleapis.com iam.googleapis.com iamcredentials.googleapis.com \
  sts.googleapis.com --project "$PROJECT_ID"
number="$(gcloud projects describe "$PROJECT_ID" --format='value(projectNumber)')"

echo "== service account for the benchmark (VMs, networks, firewall rules in this project only)"
sa="$SA_NAME@$PROJECT_ID.iam.gserviceaccount.com"
gcloud iam service-accounts describe "$sa" --project "$PROJECT_ID" >/dev/null 2>&1 ||
  gcloud iam service-accounts create "$SA_NAME" --project "$PROJECT_ID" --display-name="sct benchmark"
for role in roles/compute.instanceAdmin.v1 roles/compute.networkAdmin roles/compute.securityAdmin; do
  gcloud projects add-iam-policy-binding "$PROJECT_ID" --member="serviceAccount:$sa" --role="$role" \
    --condition=None >/dev/null
done

echo "== GitHub Actions of $REPO may act as that service account, nobody else"
gcloud iam workload-identity-pools describe github --location=global --project "$PROJECT_ID" >/dev/null 2>&1 ||
  gcloud iam workload-identity-pools create github --location=global --project "$PROJECT_ID" \
    --display-name="GitHub Actions"
gcloud iam workload-identity-pools providers describe github --workload-identity-pool=github \
  --location=global --project "$PROJECT_ID" >/dev/null 2>&1 ||
  gcloud iam workload-identity-pools providers create-oidc github --workload-identity-pool=github \
    --location=global --project "$PROJECT_ID" --issuer-uri=https://token.actions.githubusercontent.com \
    --attribute-mapping=google.subject=assertion.sub,attribute.repository=assertion.repository \
    --attribute-condition="assertion.repository == '$REPO'"
gcloud iam service-accounts add-iam-policy-binding "$sa" --project "$PROJECT_ID" \
  --role=roles/iam.workloadIdentityUser \
  --member="principalSet://iam.googleapis.com/projects/$number/locations/global/workloadIdentityPools/github/attribute.repository/$REPO" \
  >/dev/null

echo "== budget alert (e-mail only; the hard limit is in the benchmark itself)"
if gcloud services enable billingbudgets.googleapis.com --project "$PROJECT_ID" 2>/dev/null &&
   gcloud billing budgets create --billing-account="$billing" --display-name="sct benchmark" \
     --budget-amount="${BUDGET:-50}" --filter-projects="projects/$PROJECT_ID" \
     --credit-types-treatment=exclude-all-credits \
     --threshold-rule=percent=0.5 --threshold-rule=percent=0.9 --threshold-rule=percent=1.0 >/dev/null 2>&1; then
  echo "budget alert created"
else
  echo "could not create the budget alert; set one in the console (Billing -> Budgets & alerts) if you want it"
fi

cat <<EOF

Done. In GitHub: $REPO -> Settings -> Secrets and variables -> Actions -> Variables -> New repository variable:

  GCP_PROJECT          $PROJECT_ID
  GCP_WIF_PROVIDER     projects/$number/locations/global/workloadIdentityPools/github/providers/github
  GCP_SERVICE_ACCOUNT  $sa

Or with the GitHub CLI:

  gh variable set GCP_PROJECT --repo $REPO --body $PROJECT_ID
  gh variable set GCP_WIF_PROVIDER --repo $REPO --body projects/$number/locations/global/workloadIdentityPools/github/providers/github
  gh variable set GCP_SERVICE_ACCOUNT --repo $REPO --body $sa

None of these is a secret. To remove everything later: gcloud projects delete $PROJECT_ID
EOF
